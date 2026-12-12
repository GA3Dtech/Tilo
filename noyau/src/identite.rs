//! Identity: one Ed25519 key per account, a real name, a 5 km zone.
//! Prototype: a single key per account. The next version will separate the main
//! key (kept safe) from per-device subkeys.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fmt;

use crate::{geohash, maintenant_ms, Erreur, Rencontre, Resultat};

/// An author's public key: it is their identifier in the network.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CleAuteur(pub [u8; 32]);

/// Signature contexts (domain separation, security brief P0-3): every signed object is signed
/// over `len(context) || context || postcard(content)`, so a signature made for one kind of
/// object is never valid for another. Versioned: changing one is a wire format change.
pub mod contexte {
    pub const POST: &str = "tilo/post/1";
    pub const MANIFESTE: &str = "tilo/manifeste/1";
    /// Version 2 (proof of meeting): the content names the sponsor–sponsee `Rencontre`.
    pub const PARRAINAGE: &str = "tilo/parrainage/2";
    pub const MESSAGE: &str = "tilo/message/1";
    pub const BULLETIN: &str = "tilo/bulletin/1";
    pub const APPAREILS: &str = "tilo/appareils/1";
    /// Signed result of a closed votation (list of the ballots counted).
    pub const RESULTAT: &str = "tilo/resultat/1";
    pub const PILOTAGE: &str = "tilo/pilotage/2";
    /// Sync proof of identity ("I am talking to this device, now"); its message is built by
    /// `synchro::message_preuve`.
    pub const PREUVE: &str = "tilo/preuve/3";
    /// Short-lived meeting invitation (`rdv1`, proof of meeting, P0-4).
    pub const INVITATION: &str = "tilo/invitation/1";
    /// A meeting, signed by both people with the same bytes.
    pub const RENCONTRE: &str = "tilo/rencontre/1";
    /// Long-lived online invitation (`inv2`).
    pub const INVITATION_DURABLE: &str = "tilo/invitation-durable/1";
    /// A report of a post, signed by the reporter, held by the jurors only (P1-1).
    pub const SIGNALEMENT: &str = "tilo/signalement/1";
    /// A juror's verdict on a case.
    pub const VERDICT: &str = "tilo/verdict/1";
    /// An author's contestation of a decision (an eligible juror was left out).
    pub const CONTESTATION: &str = "tilo/contestation/1";

    /// A Tilo point (`points::ContenuPoint`), signed by its author.
    pub const POINT: &str = "tilo/point/1";
    /// Withdrawal of a point (sold, found, withdrawn), signed by its author.
    pub const POINT_RETRAIT: &str = "tilo/point-retrait/1";
    /// A reply from a scanner to a point's author, or a passage message (`retour::ContenuRetour`).
    pub const POINT_RETOUR: &str = "tilo/point-retour/1";
    /// Proof that the recipient collects its envelopes from a community mailbox.
    pub const BOITE: &str = "tilo/boite/1";
    /// An assembly session (`seance::ContenuSeance`), signed by its organiser.
    pub const SEANCE: &str = "tilo/seance/1";
    /// A presence token (session id, window), signed by the session's fresh key.
    pub const PRESENCE: &str = "tilo/presence/1";
    /// An assembly ballot carrying a presence token (`seance::ContenuBulletinSeance`).
    pub const BULLETIN_2: &str = "tilo/bulletin/2";
    /// The signed result of an assembly session (counts, ballot fingerprints, headcount).
    pub const RESULTAT_SEANCE: &str = "tilo/resultat-seance/1";

    pub const TOUS: [&str; 23] = [
        POST,
        MANIFESTE,
        PARRAINAGE,
        MESSAGE,
        BULLETIN,
        APPAREILS,
        RESULTAT,
        PILOTAGE,
        PREUVE,
        INVITATION,
        RENCONTRE,
        INVITATION_DURABLE,
        POINT,
        POINT_RETRAIT,
        POINT_RETOUR,
        BOITE,
        SEANCE,
        PRESENCE,
        BULLETIN_2,
        RESULTAT_SEANCE,
        SIGNALEMENT,
        VERDICT,
        CONTESTATION,
    ];
}

/// The bytes actually signed for `contenu` under `contexte`.
pub fn message_signe(contexte: &str, contenu: &impl Serialize) -> Resultat<Vec<u8>> {
    let mut message = Vec::with_capacity(64);
    message.push(contexte.len() as u8);
    message.extend_from_slice(contexte.as_bytes());
    message.extend(postcard::to_stdvec(contenu)?);
    Ok(message)
}

impl CleAuteur {
    /// Raw verification: only for messages that already carry their context
    /// (see `contexte`). Everything else goes through `verifier_avec_contexte`.
    pub(crate) fn verifier(&self, message: &[u8], signature: &Signature) -> Resultat<()> {
        let cle = VerifyingKey::from_bytes(&self.0).map_err(|_| Erreur::SignatureInvalide)?;
        cle.verify_strict(message, signature).map_err(|_| Erreur::SignatureInvalide)
    }

    /// Verifies a signature made with `Identite::signer_avec_contexte`.
    pub fn verifier_avec_contexte(
        &self,
        contexte: &'static str,
        contenu: &impl Serialize,
        signature: &Signature,
    ) -> Resultat<()> {
        self.verifier(&message_signe(contexte, contenu)?, signature)
    }

    /// Short readable form, for display and logs.
    pub fn court(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.0[..4])
    }

    /// Six digits to compare by eye ("123 456"), same format as the linked-computer fingerprint.
    pub fn empreinte(&self) -> String {
        let h = blake3::hash(&self.0);
        let n = u32::from_le_bytes([h.as_bytes()[0], h.as_bytes()[1], h.as_bytes()[2], 0]) % 1_000_000;
        format!("{:03} {:03}", n / 1000, n % 1000)
    }

    pub fn hex(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.0)
    }

    pub fn depuis_hex(texte: &str) -> Option<Self> {
        let octets = data_encoding::HEXLOWER.decode(texte.as_bytes()).ok()?;
        Some(CleAuteur(octets.try_into().ok()?))
    }
}

impl fmt::Debug for CleAuteur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CleAuteur({})", self.court())
    }
}

impl fmt::Display for CleAuteur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.court())
    }
}

/// The complete identity of an account, secret key included. It never leaves the device
/// (except to another device of the same owner, such as their personal node).
#[derive(Clone)]
pub struct Identite {
    cle: SigningKey,
    pub nom: String,
    pub zone: String,
}

impl Identite {
    /// Creates a new identity. The exact position is not kept:
    /// only the 5 km zone is.
    pub fn generer(nom: &str, lat: f64, lon: f64) -> Resultat<Self> {
        let zone = geohash::zone(lat, lon)?;
        Ok(Identite {
            cle: SigningKey::generate(&mut rand::rngs::OsRng),
            nom: nom.trim().to_string(),
            zone,
        })
    }

    pub fn depuis_octets(secret: &[u8; 32], nom: String, zone: String) -> Self {
        Identite {
            cle: SigningKey::from_bytes(secret),
            nom,
            zone,
        }
    }

    pub fn secret(&self) -> [u8; 32] {
        self.cle.to_bytes()
    }

    pub fn cle_publique(&self) -> CleAuteur {
        CleAuteur(self.cle.verifying_key().to_bytes())
    }

    /// The X25519 scalar of my key, to open mail sealed to me (`courrier.rs`).
    pub(crate) fn scalaire_x25519(&self) -> [u8; 32] {
        self.cle.to_scalar_bytes()
    }

    /// Raw signature: only for messages that already carry their context (sync proof).
    pub(crate) fn signer(&self, message: &[u8]) -> Signature {
        self.cle.sign(message)
    }

    /// Signs `contenu` for one kind of object (see `contexte`).
    pub fn signer_avec_contexte(&self, contexte: &'static str, contenu: &impl Serialize) -> Resultat<Signature> {
        Ok(self.cle.sign(&message_signe(contexte, contenu)?))
    }

    /// Invitation to share (QR code) so that a close one can add you.
    /// It carries the sponsorships received: the chain of trust travels with you.
    pub fn invitation(&self, adresse_reseau: Option<String>, parrainages: Vec<Parrainage>) -> Invitation {
        Invitation {
            cle: self.cle_publique(),
            nom: self.nom.clone(),
            zone: self.zone.clone(),
            adresse_reseau,
            parrainages,
        }
    }

    /// Vouches for a person you have met: `rencontre` is our meeting, signed by both.
    pub fn parrainer(&self, filleul: &Invitation, rencontre: &Rencontre) -> Resultat<Parrainage> {
        rencontre.verifier()?;
        if !rencontre.entre(&self.cle_publique(), &filleul.cle) {
            return Err(Erreur::Refus("cette rencontre n'est pas entre vous deux".into()));
        }
        let contenu = ContenuParrainage {
            parrain: self.cle_publique(),
            nom_parrain: self.nom.clone(),
            filleul: filleul.cle,
            nom_filleul: filleul.nom.clone(),
            horodatage: maintenant_ms().max(rencontre.horodatage()),
            rencontre: rencontre.id(),
        };
        let signature = self.signer_avec_contexte(contexte::PARRAINAGE, &contenu)?;
        Ok(Parrainage {
            contenu,
            signature,
            rencontre: rencontre.clone(),
        })
    }
}

/// What is shared by QR code: key, name, zone and network address (Iroh ticket).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Invitation {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub adresse_reseau: Option<String>,
    /// Sponsorships received by the invited person, verifiable by everyone.
    pub parrainages: Vec<Parrainage>,
}

const PREFIXE_INVITATION: &str = "inv1";

impl Invitation {
    pub fn encoder(&self) -> Resultat<String> {
        let octets = postcard::to_stdvec(self)?;
        Ok(format!(
            "{PREFIXE_INVITATION}{}",
            data_encoding::BASE64URL_NOPAD.encode(&octets)
        ))
    }

    pub fn decoder(texte: &str) -> Resultat<Self> {
        let corps = texte
            .trim()
            .strip_prefix(PREFIXE_INVITATION)
            .ok_or_else(|| Erreur::InvitationIllisible("préfixe manquant".into()))?;
        let octets = data_encoding::BASE64URL_NOPAD
            .decode(corps.as_bytes())
            .map_err(|e| Erreur::InvitationIllisible(e.to_string()))?;
        let invitation: Invitation = postcard::from_bytes(&octets)?;
        if !geohash::zone_valide(&invitation.zone) || invitation.nom.trim().is_empty() {
            return Err(Erreur::InvitationIllisible("nom ou zone invalide".into()));
        }
        // Keep only the sponsorships that are authentic and really concern this person.
        let mut invitation = invitation;
        invitation
            .parrainages
            .retain(|p| p.verifier().is_ok() && p.contenu.filleul == invitation.cle);
        Ok(invitation)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuParrainage {
    pub parrain: CleAuteur,
    pub nom_parrain: String,
    pub filleul: CleAuteur,
    pub nom_filleul: String,
    pub horodatage: u64,
    /// Id of the sponsor–sponsee `Rencontre` (`Rencontre::id`).
    pub rencontre: [u8; 32],
}

/// A sponsor vouches for a sponsored person. Signed by the sponsor, verifiable by everyone,
/// and valid only together with the meeting of the two, signed by both (proof of meeting).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parrainage {
    pub contenu: ContenuParrainage,
    pub signature: Signature,
    pub rencontre: Rencontre,
}

impl Parrainage {
    /// Date of the meeting this sponsorship refers to.
    pub fn date_de_rencontre(&self) -> Option<u64> {
        Some(self.rencontre.horodatage())
    }

    /// The sponsor's signature, and the meeting: signed by both, between the sponsor and the
    /// sponsee, the one named in the content, and not after the sponsorship.
    pub fn verifier(&self) -> Resultat<()> {
        let c = &self.contenu;
        c.parrain
            .verifier_avec_contexte(contexte::PARRAINAGE, c, &self.signature)?;
        self.rencontre.verifier()?;
        if self.rencontre.id() != c.rencontre
            || !self.rencontre.entre(&c.parrain, &c.filleul)
            || self.rencontre.horodatage() > c.horodatage + crate::limites::ECART_HORLOGE_RENCONTRE_MS
        {
            return Err(Erreur::Refus("parrainage sans rencontre valable entre parrain et filleul".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Security brief P0-3: a signature valid for one kind of object is rejected for all others.
    #[test]
    fn signature_valable_pour_un_seul_contexte() {
        let id = Identite::generer("Alice", 46.5, 6.6).unwrap();
        let contenu = (42u64, "même contenu".to_string());
        for signe in contexte::TOUS {
            let signature = id.signer_avec_contexte(signe, &contenu).unwrap();
            for verifie in contexte::TOUS {
                let ok = id
                    .cle_publique()
                    .verifier_avec_contexte(verifie, &contenu, &signature)
                    .is_ok();
                assert_eq!(ok, signe == verifie, "signed as {signe}, checked as {verifie}");
            }
            // Without any context (the old format) it is rejected too.
            assert!(id
                .cle_publique()
                .verifier(&postcard::to_stdvec(&contenu).unwrap(), &signature)
                .is_err());
        }
    }

    /// A meeting signed by both, built directly from the structures.
    pub(crate) fn rencontre_entre(a: &Identite, b: &Identite) -> Rencontre {
        use crate::rencontre::{nonce_aleatoire, DemiRencontre, InvitationEphemere};
        let t = maintenant_ms();
        let ia = InvitationEphemere::creer(a, nonce_aleatoire(), t, None).unwrap();
        let ib = InvitationEphemere::creer(b, nonce_aleatoire(), t, None).unwrap();
        DemiRencontre::creer(b, &ia, &ib, t).unwrap().completer(a).unwrap()
    }

    #[test]
    fn invitation_aller_retour() {
        let alice = Identite::generer("Alice Martin", 46.52, 6.63).unwrap();
        let bob = Identite::generer("Bob", 46.51, 6.62).unwrap();
        let parrainage = bob
            .parrainer(&alice.invitation(None, vec![]), &rencontre_entre(&alice, &bob))
            .unwrap();
        let code = alice
            .invitation(Some("ticket".into()), vec![parrainage])
            .encoder()
            .unwrap();
        let lue = Invitation::decoder(&code).unwrap();
        assert_eq!(lue.cle, alice.cle_publique());
        assert_eq!(lue.nom, "Alice Martin");
        assert_eq!(lue.parrainages.len(), 1);
        assert_eq!(lue.parrainages[0].contenu.nom_parrain, "Bob");
    }

    #[test]
    fn parrainage_signe() {
        let alice = Identite::generer("Alice", 46.52, 6.63).unwrap();
        let bob = Identite::generer("Bob", 46.51, 6.62).unwrap();
        let r = rencontre_entre(&bob, &alice);
        let mut p = alice.parrainer(&bob.invitation(None, vec![]), &r).unwrap();
        assert!(p.verifier().is_ok());
        assert_eq!(p.date_de_rencontre(), Some(r.horodatage()));
        p.contenu.nom_filleul = "Faux nom".into();
        assert!(p.verifier().is_err());
    }

    /// A sponsorship is valid only with the meeting of the sponsor and the sponsee.
    #[test]
    fn parrainage_avec_la_rencontre_d_autres_cles_refuse() {
        let alice = Identite::generer("Alice", 46.52, 6.63).unwrap();
        let bob = Identite::generer("Bob", 46.51, 6.62).unwrap();
        let carole = Identite::generer("Carole", 46.51, 6.62).unwrap();
        let ailleurs = rencontre_entre(&alice, &carole);
        assert!(alice.parrainer(&bob.invitation(None, vec![]), &ailleurs).is_err());
        // Forged by hand: the sponsor signs, but the meeting is with someone else.
        let contenu = ContenuParrainage {
            parrain: alice.cle_publique(),
            nom_parrain: "Alice".into(),
            filleul: bob.cle_publique(),
            nom_filleul: "Bob".into(),
            horodatage: maintenant_ms(),
            rencontre: ailleurs.id(),
        };
        let p = Parrainage {
            signature: alice.signer_avec_contexte(contexte::PARRAINAGE, &contenu).unwrap(),
            contenu,
            rencontre: ailleurs,
        };
        assert!(p.verifier().is_err());
        // A real meeting, but swapped in after signing: the id no longer matches.
        let mut q = p.clone();
        q.rencontre = rencontre_entre(&alice, &bob);
        assert!(q.verifier().is_err());
    }
}
