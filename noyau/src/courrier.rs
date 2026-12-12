//! Sealed mail along signed meetings (security brief P1-1), until gossip rooms exist.
//!
//! The clerk of a case (the reporter's device) must reach jurors it does not know, without a
//! server. It knows a path of meetings to each of them; it seals the body to the juror's key
//! (ephemeral X25519 converted from ed25519, ChaCha20-Poly1305) and puts it in an envelope
//! with a **source route**: the list of the next hops, each a contact of the previous one,
//! never through the reported author. Envelopes ride the normal sync: a device hands a
//! requester the envelopes whose next hop is that requester. Intermediaries see neither the
//! content nor where it started; they forward at most `COURRIER_PAR_CONTACT_JOUR` envelopes
//! per contact per day, and envelopes expire after 7 days.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use curve25519_dalek::montgomery::MontgomeryPoint;
use ed25519_dalek::VerifyingKey;
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::{CleAuteur, Erreur, Identite, Resultat};

const DOMAINE_CLE: &str = "tilo/courrier/1";

/// A body only the recipient can open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scelle {
    pub ephemere: [u8; 32],
    pub nonce: [u8; 12],
    pub chiffre: Vec<u8>,
}

/// An envelope: `route[0]` is the next hop, the last key is the recipient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Courrier {
    pub id: [u8; 16],
    pub route: Vec<CleAuteur>,
    pub expire_le: u64,
    pub scelle: Scelle,
}

impl Courrier {
    pub fn destinataire(&self) -> Option<CleAuteur> {
        self.route.last().copied()
    }

    pub fn octets(&self) -> usize {
        postcard::to_stdvec(self).map(|v| v.len()).unwrap_or(usize::MAX)
    }
}

fn montgomery(cle: &CleAuteur) -> Resultat<MontgomeryPoint> {
    Ok(VerifyingKey::from_bytes(&cle.0)
        .map_err(|_| Erreur::SignatureInvalide)?
        .to_montgomery())
}

fn cle_symetrique(partage: &MontgomeryPoint, ephemere: &[u8; 32], destinataire: &CleAuteur) -> Key {
    let mut matiere = Vec::with_capacity(96);
    matiere.extend_from_slice(partage.as_bytes());
    matiere.extend_from_slice(ephemere);
    matiere.extend_from_slice(&destinataire.0);
    Key::from(blake3::derive_key(DOMAINE_CLE, &matiere))
}

/// Seals `clair` for `destinataire`.
pub fn sceller(destinataire: &CleAuteur, clair: &[u8]) -> Resultat<Scelle> {
    let mut secret = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut secret);
    let ephemere = MontgomeryPoint::mul_base_clamped(secret).to_bytes();
    let partage = montgomery(destinataire)?.mul_clamped(secret);
    let cle = cle_symetrique(&partage, &ephemere, destinataire);
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let chiffre = ChaCha20Poly1305::new(&cle)
        .encrypt(Nonce::from_slice(&nonce), clair)
        .map_err(|_| Erreur::Refus("scellement impossible".into()))?;
    Ok(Scelle {
        ephemere,
        nonce,
        chiffre,
    })
}

impl Identite {
    /// Opens a body sealed for me.
    pub fn desceller(&self, scelle: &Scelle) -> Resultat<Vec<u8>> {
        let partage = MontgomeryPoint(scelle.ephemere).mul_clamped(self.scalaire_x25519());
        let cle = cle_symetrique(&partage, &scelle.ephemere, &self.cle_publique());
        ChaCha20Poly1305::new(&cle)
            .decrypt(Nonce::from_slice(&scelle.nonce), scelle.chiffre.as_slice())
            .map_err(|_| Erreur::Refus("courrier illisible".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seul_le_destinataire_ouvre() {
        let juree = Identite::generer("Jurée", 46.5, 6.6).unwrap();
        let passeur = Identite::generer("Passeur", 46.5, 6.6).unwrap();
        let s = sceller(&juree.cle_publique(), b"dossier confidentiel").unwrap();
        assert_eq!(juree.desceller(&s).unwrap(), b"dossier confidentiel");
        assert!(passeur.desceller(&s).is_err(), "an intermediary cannot read it");
        assert!(!s.chiffre.windows(7).any(|w| w == b"dossier"));
        let mut abime = s.clone();
        abime.chiffre[0] ^= 1;
        assert!(juree.desceller(&abime).is_err());
    }
}
