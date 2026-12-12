//! Proof of meeting (security brief P0-4) and what a QR code may contain (P1-4).
//! Design: `docs/design/preuve-de-rencontre.md`.
//!
//! "Met in person" is a fact signed by both people at the same moment:
//!
//! 1. **A** shows a short-lived signed invitation (`rdv1…`, valid `INVITATION_EPHEMERE_MS`)
//!    carrying a fresh nonce.
//! 2. **B** scans it, makes its own ephemeral invitation (nonce B) and, over a direct connection
//!    (or by showing `rdm1…` when there is no network), sends it to A.
//! 3. Both screens show the same 4-digit short authentication string (`sas`), computed from both
//!    keys and both nonces: they compare it and confirm.
//! 4. B signs the `ContenuRencontre`, A countersigns it: the `Rencontre` is complete and both keep
//!    it. A nonce may complete with up to `RENCONTRES_PAR_INVITATION` different people.
//!
//! Long-lived invitations (`inv2…`, at most `INVITATION_DURABLE_MAX_MS`) are signed and dated
//! and only ever create an *online* contact.

use ed25519_dalek::Signature;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::identite::contexte;
use crate::limites::{
    ECART_HORLOGE_RENCONTRE_MS, INVITATION_DURABLE_MAX_MS, INVITATION_EPHEMERE_MS, NOM_MAX_CARACTERES,
};
use crate::{geohash, CleAuteur, Erreur, Identite, Invitation, Parrainage, Resultat};

/// Personal meeting invitation (QR code shown on demand, never printed).
pub const PREFIXE_INVITATION_EPHEMERE: &str = "rdv1";
/// B's signed half of a meeting, shown as a QR code when there is no network.
pub const PREFIXE_DEMI_RENCONTRE: &str = "rdm1";
/// Long-lived online invitation (may be sent by chat): creates an online contact only.
pub const PREFIXE_INVITATION_DURABLE: &str = "inv2";

pub type Nonce = [u8; 16];

pub fn nonce_aleatoire() -> Nonce {
    use rand::RngCore;
    let mut n = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut n);
    n
}

fn encoder_code(prefixe: &str, valeur: &impl Serialize) -> Resultat<String> {
    Ok(format!(
        "{prefixe}{}",
        data_encoding::BASE64URL_NOPAD.encode(&postcard::to_stdvec(valeur)?)
    ))
}

fn decoder_code<T: DeserializeOwned>(prefixe: &str, texte: &str) -> Resultat<T> {
    let corps = texte
        .trim()
        .strip_prefix(prefixe)
        .ok_or_else(|| Erreur::InvitationIllisible("préfixe manquant".into()))?;
    let octets = data_encoding::BASE64URL_NOPAD
        .decode(corps.as_bytes())
        .map_err(|e| Erreur::InvitationIllisible(e.to_string()))?;
    Ok(postcard::from_bytes(&octets)?)
}

fn verifier_nom_zone(nom: &str, zone: &str) -> Resultat<()> {
    if !geohash::zone_valide(zone) || nom.trim().is_empty() || nom.chars().count() > NOM_MAX_CARACTERES {
        return Err(Erreur::InvitationIllisible("nom ou zone invalide".into()));
    }
    Ok(())
}

// --- Ephemeral invitation (rdv1) ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuInvitationEphemere {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub nonce: Nonce,
    pub emise_le: u64,
    /// Network address, so that the scanner can answer at once. Personal: this code is shown
    /// on demand only and blanked after `INVITATION_EPHEMERE_MS`.
    pub adresse_reseau: Option<String>,
}

/// Shown as a QR code (`rdv1…`), signed under `tilo/invitation/1`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvitationEphemere {
    pub contenu: ContenuInvitationEphemere,
    pub signature: Signature,
}

impl InvitationEphemere {
    pub fn creer(identite: &Identite, nonce: Nonce, emise_le: u64, adresse_reseau: Option<String>) -> Resultat<Self> {
        let contenu = ContenuInvitationEphemere {
            cle: identite.cle_publique(),
            nom: identite.nom.clone(),
            zone: identite.zone.clone(),
            nonce,
            emise_le,
            adresse_reseau,
        };
        let signature = identite.signer_avec_contexte(contexte::INVITATION, &contenu)?;
        Ok(InvitationEphemere { contenu, signature })
    }

    /// Signature, name and zone, and freshness: `|maintenant − emise_le| ≤ INVITATION_EPHEMERE_MS`.
    pub fn verifier(&self, maintenant: u64) -> Resultat<()> {
        let c = &self.contenu;
        c.cle
            .verifier_avec_contexte(contexte::INVITATION, c, &self.signature)?;
        verifier_nom_zone(&c.nom, &c.zone)?;
        if maintenant.abs_diff(c.emise_le) > INVITATION_EPHEMERE_MS {
            return Err(Erreur::Refus("invitation expirée : demandez-lui de montrer un nouveau code".into()));
        }
        Ok(())
    }

    /// The contact data carried by this invitation (no sponsorships: they come with the summary).
    pub fn vers_invitation(&self) -> Invitation {
        Invitation {
            cle: self.contenu.cle,
            nom: self.contenu.nom.clone(),
            zone: self.contenu.zone.clone(),
            adresse_reseau: self.contenu.adresse_reseau.clone(),
            parrainages: vec![],
        }
    }

    pub fn encoder(&self) -> Resultat<String> {
        encoder_code(PREFIXE_INVITATION_EPHEMERE, self)
    }

    /// Parses only: the caller checks it with `verifier` (or `Compte::lire_invitation_rencontre`).
    pub fn decoder(texte: &str) -> Resultat<Self> {
        decoder_code(PREFIXE_INVITATION_EPHEMERE, texte)
    }
}

// --- Meeting ---

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuRencontre {
    /// The one who showed the QR code.
    pub a: CleAuteur,
    /// The one who scanned it.
    pub b: CleAuteur,
    pub nonce_a: Nonce,
    pub nonce_b: Nonce,
    /// B's clock, checked by A (± `ECART_HORLOGE_RENCONTRE_MS`).
    pub horodatage: u64,
}

impl ContenuRencontre {
    pub fn sas(&self) -> String {
        sas(&self.a, &self.b, &self.nonce_a, &self.nonce_b)
    }
}

/// A meeting signed by both people (same bytes, context `tilo/rencontre/1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rencontre {
    pub contenu: ContenuRencontre,
    pub signature_a: Signature,
    pub signature_b: Signature,
}

impl Rencontre {
    /// `blake3(postcard(contenu))`: what a sponsorship refers to.
    pub fn id(&self) -> [u8; 32] {
        *blake3::hash(&postcard::to_stdvec(&self.contenu).unwrap_or_default()).as_bytes()
    }

    pub fn verifier(&self) -> Resultat<()> {
        let c = &self.contenu;
        if c.a == c.b {
            return Err(Erreur::Refus("on ne se rencontre pas soi-même".into()));
        }
        c.a.verifier_avec_contexte(contexte::RENCONTRE, c, &self.signature_a)?;
        c.b.verifier_avec_contexte(contexte::RENCONTRE, c, &self.signature_b)
    }

    /// Is this a meeting between `x` and `y` (in either order)?
    pub fn entre(&self, x: &CleAuteur, y: &CleAuteur) -> bool {
        let c = &self.contenu;
        (c.a == *x && c.b == *y) || (c.a == *y && c.b == *x)
    }

    /// The other person, if `moi` took part.
    pub fn autre(&self, moi: &CleAuteur) -> Option<CleAuteur> {
        let c = &self.contenu;
        if c.a == *moi {
            Some(c.b)
        } else if c.b == *moi {
            Some(c.a)
        } else {
            None
        }
    }

    pub fn horodatage(&self) -> u64 {
        self.contenu.horodatage
    }
}

/// B's half: the content signed by B, plus B's own signed ephemeral invitation (who B is,
/// where to reach them). Sent over the network, or shown as `rdm1…` without network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemiRencontre {
    pub contenu: ContenuRencontre,
    pub signature_b: Signature,
    pub invitation_b: InvitationEphemere,
}

impl DemiRencontre {
    pub fn creer(identite: &Identite, invitation_a: &InvitationEphemere, invitation_b: &InvitationEphemere, maintenant: u64) -> Resultat<Self> {
        let contenu = ContenuRencontre {
            a: invitation_a.contenu.cle,
            b: identite.cle_publique(),
            nonce_a: invitation_a.contenu.nonce,
            nonce_b: invitation_b.contenu.nonce,
            horodatage: maintenant,
        };
        let signature_b = identite.signer_avec_contexte(contexte::RENCONTRE, &contenu)?;
        Ok(DemiRencontre {
            contenu,
            signature_b,
            invitation_b: invitation_b.clone(),
        })
    }

    /// B's invitation is genuine and fresh, matches the content, and B's signature is valid.
    pub fn verifier(&self, maintenant: u64) -> Resultat<()> {
        self.invitation_b.verifier(maintenant)?;
        let c = &self.contenu;
        if self.invitation_b.contenu.cle != c.b || self.invitation_b.contenu.nonce != c.nonce_b || c.a == c.b {
            return Err(Erreur::Refus("demi-rencontre incohérente".into()));
        }
        c.b.verifier_avec_contexte(contexte::RENCONTRE, c, &self.signature_b)
    }

    /// A countersigns.
    pub fn completer(&self, identite: &Identite) -> Resultat<Rencontre> {
        Ok(Rencontre {
            contenu: self.contenu.clone(),
            signature_a: identite.signer_avec_contexte(contexte::RENCONTRE, &self.contenu)?,
            signature_b: self.signature_b,
        })
    }

    pub fn encoder(&self) -> Resultat<String> {
        encoder_code(PREFIXE_DEMI_RENCONTRE, self)
    }

    pub fn decoder(texte: &str) -> Resultat<Self> {
        decoder_code(PREFIXE_DEMI_RENCONTRE, texte)
    }
}

/// Short authentication string: 4 digits both screens show, from both keys and both nonces.
/// A screenshot relayed live by an accomplice leads to different digits on the two screens.
pub fn sas(a: &CleAuteur, b: &CleAuteur, nonce_a: &Nonce, nonce_b: &Nonce) -> String {
    let mut h = blake3::Hasher::new();
    h.update(b"tilo/sas/1");
    h.update(&a.0);
    h.update(&b.0);
    h.update(nonce_a);
    h.update(nonce_b);
    let octets = h.finalize();
    let n = u32::from_le_bytes([octets.as_bytes()[0], octets.as_bytes()[1], octets.as_bytes()[2], octets.as_bytes()[3]]) % 10_000;
    format!("{n:04}")
}

/// SAS of a meeting between `a` (showed the code) and `b` (scanned it).
pub fn sas_invitations(a: &InvitationEphemere, b: &InvitationEphemere) -> String {
    sas(&a.contenu.cle, &b.contenu.cle, &a.contenu.nonce, &b.contenu.nonce)
}

// --- Long-lived online invitation (inv2) ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuInvitationDurable {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub emise_le: u64,
    pub expire_le: u64,
    /// Given privately (chat), so it may carry an address.
    pub adresse_reseau: Option<String>,
    pub parrainages: Vec<Parrainage>,
}

/// `inv2…`, signed under `tilo/invitation-durable/1`. Creates an online contact only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvitationDurable {
    pub contenu: ContenuInvitationDurable,
    pub signature: Signature,
}

impl InvitationDurable {
    pub fn creer(
        identite: &Identite,
        adresse_reseau: Option<String>,
        parrainages: Vec<Parrainage>,
        emise_le: u64,
        duree_ms: u64,
    ) -> Resultat<Self> {
        let contenu = ContenuInvitationDurable {
            cle: identite.cle_publique(),
            nom: identite.nom.clone(),
            zone: identite.zone.clone(),
            emise_le,
            expire_le: emise_le + duree_ms.min(INVITATION_DURABLE_MAX_MS),
            adresse_reseau,
            parrainages,
        };
        let signature = identite.signer_avec_contexte(contexte::INVITATION_DURABLE, &contenu)?;
        Ok(InvitationDurable { contenu, signature })
    }

    pub fn verifier(&self, maintenant: u64) -> Resultat<()> {
        let c = &self.contenu;
        c.cle
            .verifier_avec_contexte(contexte::INVITATION_DURABLE, c, &self.signature)?;
        verifier_nom_zone(&c.nom, &c.zone)?;
        if c.expire_le < c.emise_le || c.expire_le - c.emise_le > INVITATION_DURABLE_MAX_MS {
            return Err(Erreur::Refus("durée d'invitation invalide".into()));
        }
        if maintenant > c.expire_le || c.emise_le > maintenant + ECART_HORLOGE_RENCONTRE_MS {
            return Err(Erreur::Refus("invitation expirée".into()));
        }
        Ok(())
    }

    /// Contact data, keeping only the sponsorships that are authentic and concern this person.
    pub fn vers_invitation(&self) -> Invitation {
        let c = &self.contenu;
        Invitation {
            cle: c.cle,
            nom: c.nom.clone(),
            zone: c.zone.clone(),
            adresse_reseau: c.adresse_reseau.clone(),
            parrainages: c
                .parrainages
                .iter()
                .filter(|p| p.contenu.filleul == c.cle && p.verifier().is_ok())
                .cloned()
                .collect(),
        }
    }

    pub fn encoder(&self) -> Resultat<String> {
        encoder_code(PREFIXE_INVITATION_DURABLE, self)
    }

    pub fn decoder(texte: &str) -> Resultat<Self> {
        decoder_code(PREFIXE_INVITATION_DURABLE, texte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limites::{INVITATION_DURABLE_MAX_MS, INVITATION_EPHEMERE_MS};

    const T: u64 = 1_900_000_000_000;

    fn id(nom: &str) -> Identite {
        Identite::generer(nom, 46.52, 6.63).unwrap()
    }

    fn rencontre(a: &Identite, b: &Identite) -> (InvitationEphemere, DemiRencontre) {
        let ia = InvitationEphemere::creer(a, nonce_aleatoire(), T, Some("adresse-a".into())).unwrap();
        let ib = InvitationEphemere::creer(b, nonce_aleatoire(), T + 1000, None).unwrap();
        (ia.clone(), DemiRencontre::creer(b, &ia, &ib, T + 2000).unwrap())
    }

    #[test]
    fn invitation_ephemere_aller_retour_et_expiration() {
        let alice = id("Alice");
        let inv = InvitationEphemere::creer(&alice, nonce_aleatoire(), T, Some("adr".into())).unwrap();
        let code = inv.encoder().unwrap();
        assert!(code.starts_with("rdv1"));
        let lue = InvitationEphemere::decoder(&code).unwrap();
        assert_eq!(lue, inv);
        assert!(lue.verifier(T + INVITATION_EPHEMERE_MS).is_ok());
        assert!(lue.verifier(T + INVITATION_EPHEMERE_MS + 1).is_err(), "expired");
        let mut falsifiee = lue.clone();
        falsifiee.contenu.nom = "Mallory".into();
        assert!(falsifiee.verifier(T).is_err());
        assert!(InvitationEphemere::decoder("inv1abc").is_err());
    }

    #[test]
    fn rencontre_signee_par_les_deux() {
        let (alice, bob) = (id("Alice"), id("Bob"));
        let (ia, demi) = rencontre(&alice, &bob);
        demi.verifier(T + 3000).unwrap();
        let code = demi.encoder().unwrap();
        assert!(code.starts_with("rdm1"));
        assert_eq!(DemiRencontre::decoder(&code).unwrap(), demi);
        let r = demi.completer(&alice).unwrap();
        r.verifier().unwrap();
        assert!(r.entre(&bob.cle_publique(), &alice.cle_publique()));
        assert_eq!(r.autre(&alice.cle_publique()), Some(bob.cle_publique()));
        assert_eq!(r.contenu.sas(), sas_invitations(&ia, &demi.invitation_b));
        assert_eq!(r.contenu.sas().len(), 4);
    }

    /// Each signed field is covered by each signature.
    #[test]
    fn champ_falsifie_casse_chaque_signature() {
        let (alice, bob) = (id("Alice"), id("Bob"));
        let r = rencontre(&alice, &bob).1.completer(&alice).unwrap();
        let carole = id("Carole").cle_publique();
        let falsifications: Vec<Box<dyn Fn(&mut ContenuRencontre)>> = vec![
            Box::new(|c| c.a = carole),
            Box::new(|c| c.b = carole),
            Box::new(|c| c.nonce_a[0] ^= 1),
            Box::new(|c| c.nonce_b[0] ^= 1),
            Box::new(|c| c.horodatage += 1),
        ];
        for f in falsifications {
            let mut x = r.clone();
            f(&mut x.contenu);
            assert!(x.verifier().is_err());
        }
        let mut x = r.clone();
        x.signature_a = x.signature_b;
        assert!(x.verifier().is_err(), "B's signature is not A's");
    }

    /// P0-3 style: a meeting signature is worth nothing under any other context.
    #[test]
    fn signature_de_rencontre_valable_pour_un_seul_contexte() {
        let (alice, bob) = (id("Alice"), id("Bob"));
        let r = rencontre(&alice, &bob).1.completer(&alice).unwrap();
        for autre in contexte::TOUS.iter().filter(|c| **c != contexte::RENCONTRE) {
            assert!(alice
                .cle_publique()
                .verifier_avec_contexte(autre, &r.contenu, &r.signature_a)
                .is_err());
        }
    }

    #[test]
    fn sas_differe_avec_un_autre_nonce() {
        let (a, b) = (id("A").cle_publique(), id("B").cle_publique());
        let (n1, n2) = (nonce_aleatoire(), nonce_aleatoire());
        assert_eq!(sas(&a, &b, &n1, &n2), sas(&a, &b, &n1, &n2));
        let differents = (0..20).filter(|_| sas(&a, &b, &n1, &nonce_aleatoire()) != sas(&a, &b, &n1, &n2)).count();
        assert!(differents >= 18);
    }

    #[test]
    fn invitation_durable_datee_et_bornee() {
        let alice = id("Alice");
        let inv = InvitationDurable::creer(&alice, Some("adr".into()), vec![], T, 2 * INVITATION_DURABLE_MAX_MS).unwrap();
        assert_eq!(inv.contenu.expire_le - inv.contenu.emise_le, INVITATION_DURABLE_MAX_MS, "capped");
        let lue = InvitationDurable::decoder(&inv.encoder().unwrap()).unwrap();
        assert!(lue.verifier(T + 1000).is_ok());
        assert!(lue.verifier(T + INVITATION_DURABLE_MAX_MS + 1).is_err());
        let mut longue = lue.clone();
        longue.contenu.expire_le += 1;
        assert!(longue.verifier(T).is_err());
    }

    #[test]
    fn decodage_d_octets_quelconques_sans_panique() {
        let mut graine: u64 = 0xbeef;
        for taille in [0usize, 1, 16, 100, 600] {
            for _ in 0..200 {
                let b: Vec<u8> = (0..taille)
                    .map(|_| {
                        graine ^= graine << 13;
                        graine ^= graine >> 7;
                        graine ^= graine << 17;
                        graine as u8
                    })
                    .collect();
                let texte = data_encoding::BASE64URL_NOPAD.encode(&b);
                let _ = InvitationEphemere::decoder(&format!("rdv1{texte}"));
                let _ = DemiRencontre::decoder(&format!("rdm1{texte}"));
                let _ = InvitationDurable::decoder(&format!("inv2{texte}"));
            }
        }
    }
}
