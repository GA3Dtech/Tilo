//! Replies to Tilo points and sealed envelopes (`docs/design/points-tilo.md` §3.3, §7).
//!
//! Everything a stranger sends back to a point's author (contact the seller, "I saw the cat",
//! a vote on a place question) and every later passage message is one signed structure,
//! `Retour`, sealed in an `Enveloppe` that only its recipient can open:
//!
//! - X25519 keys derived from the Ed25519 account keys (no new key to exchange: the point
//!   already carries its author's key), a fresh ephemeral key per envelope;
//! - ChaCha20-Poly1305 (already used for backups), key derived with blake3;
//! - the visible part (`pour`, `point`, `expire_le`) is authenticated as associated data, so a
//!   carrier cannot re-address an envelope.
//!
//! Carriers (contacts during sync, community mailboxes) see only the recipient key, the point
//! id, the size and the expiry. A community mailbox also requires a small proof of work
//! (`travail`), so that freshly generated keys cannot flood it.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use curve25519_dalek::montgomery::MontgomeryPoint;
use ed25519_dalek::{Signature, SigningKey, VerifyingKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::identite::contexte;
use crate::limites::*;
use crate::points::{contient_adresse_personnelle, IdPoint};
use crate::{geohash, CleAuteur, Erreur, Identite, Resultat};

/// Format version of `ContenuRetour`.
pub const VERSION_RETOUR: u8 = 1;
/// Key derivation context of a sealed envelope.
const CONTEXTE_CLE: &str = "tilo/enveloppe/1 cle";
/// Proof of work context.
const CONTEXTE_TRAVAIL: &str = "tilo/enveloppe/1 travail";

fn refus(texte: &str) -> Erreur {
    Erreur::Refus(texte.to_string())
}

/// What a reply says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GenreRetour {
    /// First contact about a point (listing, shop window, place): opens a passage contact.
    Contact { texte: String },
    /// "I saw it" on a lost/found point, with the 5 km zone where it was seen.
    Vu { texte: String, zone: Option<String> },
    /// A vote on a place question (consultative): one per key, counted by the author.
    Vote { choix: u8 },
    /// A later message between the two sides of a passage contact.
    Message { texte: String },
}

impl GenreRetour {
    pub fn texte(&self) -> Option<&str> {
        match self {
            GenreRetour::Contact { texte } | GenreRetour::Vu { texte, .. } | GenreRetour::Message { texte } => {
                Some(texte)
            }
            GenreRetour::Vote { .. } => None,
        }
    }
}

/// The signed part of a reply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuRetour {
    pub version: u8,
    /// The point this is about.
    pub point: IdPoint,
    pub de: CleAuteur,
    /// Recipient: the point's author, or the scanner when the author answers.
    pub a: CleAuteur,
    /// Sender's display name as signed.
    pub nom: String,
    pub horodatage: u64,
    pub genre: GenreRetour,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retour {
    pub contenu: ContenuRetour,
    pub signature: Signature,
}

impl Retour {
    pub fn signer(identite: &Identite, point: IdPoint, a: CleAuteur, genre: GenreRetour, horodatage: u64) -> Resultat<Self> {
        let contenu = ContenuRetour {
            version: VERSION_RETOUR,
            point,
            de: identite.cle_publique(),
            a,
            nom: identite.nom.clone(),
            horodatage,
            genre,
        };
        contenu.valider()?;
        let signature = identite.signer_avec_contexte(contexte::POINT_RETOUR, &contenu)?;
        Ok(Retour { contenu, signature })
    }

    pub fn verifier(&self) -> Resultat<()> {
        self.contenu.valider()?;
        self.contenu
            .de
            .verifier_avec_contexte(contexte::POINT_RETOUR, &self.contenu, &self.signature)
    }

    /// Short stable id (duplicates arriving by two paths).
    pub fn id(&self) -> [u8; 32] {
        *blake3::hash(&postcard::to_stdvec(self).unwrap_or_default()).as_bytes()
    }
}

impl ContenuRetour {
    /// Everything but the signature: lengths, text only, no personal address, valid zone.
    pub fn valider(&self) -> Resultat<()> {
        if self.version != VERSION_RETOUR {
            return Err(refus("version de réponse inconnue"));
        }
        if self.de == self.a {
            return Err(refus("réponse à soi-même"));
        }
        let nom = self.nom.trim();
        if nom.is_empty() || nom.chars().count() > NOM_MAX_CARACTERES {
            return Err(refus("nom vide ou trop long"));
        }
        if let Some(texte) = self.genre.texte() {
            let n = texte.chars().count();
            if n == 0 || n > PASSAGE_MESSAGE_MAX_CARACTERES {
                return Err(refus("message vide ou trop long (500 caractères au plus)"));
            }
            // A stranger never receives an invitation or a network address this way.
            if contient_adresse_personnelle(texte) {
                return Err(refus("pas d'invitation ni d'adresse dans un message de passage"));
            }
        }
        if let GenreRetour::Vu { zone: Some(z), .. } = &self.genre {
            if !geohash::zone_valide(z) {
                return Err(refus("zone invalide"));
            }
        }
        Ok(())
    }
}

/// A reply sealed for its recipient. Carriers see `pour`, `point`, `expire_le` and the size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enveloppe {
    pub pour: CleAuteur,
    pub point: IdPoint,
    pub expire_le: u64,
    /// Proof of work nonce (see `travail_valide`); 0 when none was computed.
    pub travail: u64,
    /// Ephemeral X25519 public key (32 bytes) followed by the ChaCha20-Poly1305 ciphertext.
    pub chiffre: Vec<u8>,
}

/// X25519 public key of an account key (Edwards → Montgomery).
fn x25519_public(cle: &CleAuteur) -> Resultat<MontgomeryPoint> {
    let verifiante = VerifyingKey::from_bytes(&cle.0).map_err(|_| Erreur::SignatureInvalide)?;
    Ok(verifiante.to_montgomery())
}

fn cle_symetrique(partage: &MontgomeryPoint, ephemere: &MontgomeryPoint, pour: &CleAuteur) -> Key {
    let mut entree = Vec::with_capacity(96);
    entree.extend_from_slice(partage.as_bytes());
    entree.extend_from_slice(ephemere.as_bytes());
    entree.extend_from_slice(&pour.0);
    Key::from(blake3::derive_key(CONTEXTE_CLE, &entree))
}

fn donnees_associees(pour: &CleAuteur, point: &IdPoint, expire_le: u64) -> Vec<u8> {
    postcard::to_stdvec(&(pour, point, expire_le)).unwrap_or_default()
}

/// Number of leading zero bits of a hash.
fn zeros_en_tete(octets: &[u8]) -> u32 {
    let mut n = 0;
    for o in octets {
        if *o == 0 {
            n += 8;
        } else {
            return n + o.leading_zeros();
        }
    }
    n
}

impl Enveloppe {
    /// Seals `retour` for its recipient (`retour.contenu.a`), valid `ENVELOPPE_DUREE_MS`
    /// from `maintenant`. No proof of work (see `prouver_travail`).
    pub fn sceller(retour: &Retour, maintenant: u64) -> Resultat<Self> {
        let pour = retour.contenu.a;
        let point = retour.contenu.point;
        let expire_le = maintenant + ENVELOPPE_DUREE_MS;
        let mut secret = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut secret);
        let ephemere = MontgomeryPoint::mul_base_clamped(secret);
        let partage = x25519_public(&pour)?.mul_clamped(secret);
        let chiffreur = ChaCha20Poly1305::new(&cle_symetrique(&partage, &ephemere, &pour));
        let clair = postcard::to_stdvec(retour)?;
        let aad = donnees_associees(&pour, &point, expire_le);
        // One fresh key per envelope: a zero nonce is safe.
        let chiffre = chiffreur
            .encrypt(Nonce::from_slice(&[0u8; 12]), Payload { msg: &clair, aad: &aad })
            .map_err(|_| refus("chiffrement impossible"))?;
        let mut octets = ephemere.as_bytes().to_vec();
        octets.extend(chiffre);
        if octets.len() > ENVELOPPE_MAX_OCTETS {
            return Err(refus("enveloppe trop lourde"));
        }
        Ok(Enveloppe {
            pour,
            point,
            expire_le,
            travail: 0,
            chiffre: octets,
        })
    }

    /// Opens an envelope addressed to me and checks the reply inside: signature, recipient
    /// and point must match the visible part.
    pub fn ouvrir(&self, identite: &Identite) -> Resultat<Retour> {
        if self.pour != identite.cle_publique() {
            return Err(refus("cette enveloppe est pour quelqu'un d'autre"));
        }
        if self.chiffre.len() < 32 + 16 || self.chiffre.len() > ENVELOPPE_MAX_OCTETS {
            return Err(refus("enveloppe illisible"));
        }
        let mut ephemere = [0u8; 32];
        ephemere.copy_from_slice(&self.chiffre[..32]);
        let ephemere = MontgomeryPoint(ephemere);
        let secret = SigningKey::from_bytes(&identite.secret()).to_scalar_bytes();
        let partage = ephemere.mul_clamped(secret);
        let chiffreur = ChaCha20Poly1305::new(&cle_symetrique(&partage, &ephemere, &self.pour));
        let aad = donnees_associees(&self.pour, &self.point, self.expire_le);
        let clair = chiffreur
            .decrypt(
                Nonce::from_slice(&[0u8; 12]),
                Payload {
                    msg: &self.chiffre[32..],
                    aad: &aad,
                },
            )
            .map_err(|_| refus("enveloppe illisible"))?;
        let retour: Retour = postcard::from_bytes(&clair)?;
        retour.verifier()?;
        if retour.contenu.a != self.pour || retour.contenu.point != self.point {
            return Err(refus("enveloppe incohérente avec son contenu"));
        }
        Ok(retour)
    }

    /// Fingerprint (duplicates, mailbox bookkeeping).
    pub fn empreinte(&self) -> [u8; 32] {
        *blake3::hash(&postcard::to_stdvec(self).unwrap_or_default()).as_bytes()
    }

    fn hachage_travail(&self, travail: u64) -> [u8; 32] {
        let mut h = blake3::Hasher::new_derive_key(CONTEXTE_TRAVAIL);
        h.update(&self.pour.0);
        h.update(&self.point.0);
        h.update(&self.expire_le.to_le_bytes());
        h.update(blake3::hash(&self.chiffre).as_bytes());
        h.update(&travail.to_le_bytes());
        *h.finalize().as_bytes()
    }

    /// Finds a proof of work of `bits` leading zero bits (about a second on a phone at
    /// `ENVELOPPE_TRAVAIL_BITS`).
    pub fn prouver_travail(&mut self, bits: u32) {
        let mut n: u64 = rand::random::<u32>() as u64;
        while zeros_en_tete(&self.hachage_travail(n)) < bits {
            n = n.wrapping_add(1);
        }
        self.travail = n;
    }

    pub fn travail_valide(&self, bits: u32) -> bool {
        zeros_en_tete(&self.hachage_travail(self.travail)) >= bits
    }

    /// Visible checks every carrier makes: size, not expired, not valid for too long.
    pub fn verifier_forme(&self, maintenant: u64) -> Resultat<()> {
        if self.chiffre.len() < 32 + 16 || self.chiffre.len() > ENVELOPPE_MAX_OCTETS {
            return Err(refus("taille d'enveloppe invalide"));
        }
        if self.expire_le <= maintenant {
            return Err(refus("enveloppe expirée"));
        }
        if self.expire_le > maintenant + ENVELOPPE_DUREE_MS + ECART_HORLOGE_RENCONTRE_MS {
            return Err(refus("enveloppe valable trop longtemps"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maintenant_ms;

    fn personnes() -> (Identite, Identite, Identite) {
        (
            Identite::generer("Vendeuse", 46.52, 6.63).unwrap(),
            Identite::generer("Acheteur", 46.52, 6.63).unwrap(),
            Identite::generer("Curieuse", 46.52, 6.63).unwrap(),
        )
    }

    fn contact(de: &Identite, a: &Identite, texte: &str) -> Retour {
        Retour::signer(
            de,
            IdPoint([7; 16]),
            a.cle_publique(),
            GenreRetour::Contact { texte: texte.into() },
            maintenant_ms(),
        )
        .unwrap()
    }

    #[test]
    fn seul_le_destinataire_ouvre_l_enveloppe() {
        let (vendeuse, acheteur, curieuse) = personnes();
        let retour = contact(&acheteur, &vendeuse, "Le vélo est encore là ?");
        let enveloppe = Enveloppe::sceller(&retour, maintenant_ms()).unwrap();
        assert_eq!(enveloppe.pour, vendeuse.cle_publique());
        assert_eq!(enveloppe.ouvrir(&vendeuse).unwrap(), retour);
        assert!(enveloppe.ouvrir(&curieuse).is_err(), "someone else");
        // Re-addressed to someone else by a carrier: cannot be opened.
        let mut detournee = enveloppe.clone();
        detournee.pour = curieuse.cle_publique();
        assert!(detournee.ouvrir(&curieuse).is_err());
        // Visible part changed (expiry pushed back): authentication fails.
        let mut prolongee = enveloppe.clone();
        prolongee.expire_le += 1;
        assert!(prolongee.ouvrir(&vendeuse).is_err());
        // Ciphertext tampered with.
        let mut abimee = enveloppe;
        let n = abimee.chiffre.len() - 1;
        abimee.chiffre[n] ^= 1;
        assert!(abimee.ouvrir(&vendeuse).is_err());
        // The plaintext does not appear in the envelope.
        let brut = postcard::to_stdvec(&retour).unwrap();
        assert!(!detournee.chiffre.windows(brut.len()).any(|w| w == brut));
    }

    #[test]
    fn retour_signe_et_borne() {
        let (vendeuse, acheteur, _) = personnes();
        let mut r = contact(&acheteur, &vendeuse, "Bonjour");
        assert!(r.verifier().is_ok());
        r.contenu.nom = "Autre nom".into();
        assert!(r.verifier().is_err(), "signature covers the name");
        let long = "x".repeat(PASSAGE_MESSAGE_MAX_CARACTERES + 1);
        assert!(Retour::signer(
            &acheteur,
            IdPoint([1; 16]),
            vendeuse.cle_publique(),
            GenreRetour::Message { texte: long },
            0
        )
        .is_err());
        let invitation = format!("viens inv2{}", "A".repeat(40));
        assert!(Retour::signer(
            &acheteur,
            IdPoint([1; 16]),
            vendeuse.cle_publique(),
            GenreRetour::Message { texte: invitation },
            0
        )
        .is_err());
        // An envelope whose inner reply names another point is refused.
        let autre = Retour::signer(
            &acheteur,
            IdPoint([9; 16]),
            vendeuse.cle_publique(),
            GenreRetour::Vote { choix: 1 },
            0,
        )
        .unwrap();
        let mut e = Enveloppe::sceller(&autre, maintenant_ms()).unwrap();
        e.point = IdPoint([7; 16]);
        assert!(e.ouvrir(&vendeuse).is_err());
    }

    #[test]
    fn preuve_de_travail() {
        let (vendeuse, acheteur, _) = personnes();
        let mut e = Enveloppe::sceller(&contact(&acheteur, &vendeuse, "Bonjour"), maintenant_ms()).unwrap();
        e.prouver_travail(12);
        assert!(e.travail_valide(12));
        let mut faux = e.clone();
        faux.travail = faux.travail.wrapping_add(1);
        // Changing the nonce (or the envelope) breaks the proof, except by rare luck.
        let mut casse = 0;
        for i in 1..20u64 {
            faux.travail = e.travail.wrapping_add(i);
            if !faux.travail_valide(12) {
                casse += 1;
            }
        }
        assert!(casse >= 17);
        assert!(e.verifier_forme(maintenant_ms()).is_ok());
        assert!(e.verifier_forme(e.expire_le).is_err(), "expired");
    }
}
