//! Identity: one Ed25519 key per account, a real name, a 5 km zone.
//! Prototype: a single key per account. The next version will separate the main
//! key (kept safe) from per-device subkeys.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fmt;

use crate::{geohash, maintenant_ms, Erreur, Resultat};

/// An author's public key: it is their identifier in the network.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CleAuteur(pub [u8; 32]);

impl CleAuteur {
    pub fn verifier(&self, message: &[u8], signature: &Signature) -> Resultat<()> {
        let cle = VerifyingKey::from_bytes(&self.0).map_err(|_| Erreur::SignatureInvalide)?;
        cle.verify(message, signature).map_err(|_| Erreur::SignatureInvalide)
    }

    /// Short readable form, for display and logs.
    pub fn court(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.0[..4])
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

    pub fn signer(&self, message: &[u8]) -> Signature {
        self.cle.sign(message)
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

    /// Vouches for a person you have met.
    pub fn parrainer(&self, filleul: &Invitation) -> Resultat<Parrainage> {
        let contenu = ContenuParrainage {
            parrain: self.cle_publique(),
            nom_parrain: self.nom.clone(),
            filleul: filleul.cle,
            nom_filleul: filleul.nom.clone(),
            horodatage: maintenant_ms(),
        };
        let signature = self.signer(&postcard::to_stdvec(&contenu)?);
        Ok(Parrainage { contenu, signature })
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
}

/// A sponsor vouches for a sponsored person. Signed by the sponsor, verifiable by everyone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parrainage {
    pub contenu: ContenuParrainage,
    pub signature: Signature,
}

impl Parrainage {
    pub fn verifier(&self) -> Resultat<()> {
        let message = postcard::to_stdvec(&self.contenu)?;
        self.contenu.parrain.verifier(&message, &self.signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitation_aller_retour() {
        let alice = Identite::generer("Alice Martin", 46.52, 6.63).unwrap();
        let bob = Identite::generer("Bob", 46.51, 6.62).unwrap();
        let parrainage = bob.parrainer(&alice.invitation(None, vec![])).unwrap();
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
        let mut p = alice.parrainer(&bob.invitation(None, vec![])).unwrap();
        assert!(p.verifier().is_ok());
        p.contenu.nom_filleul = "Faux nom".into();
        assert!(p.verifier().is_err());
    }
}
