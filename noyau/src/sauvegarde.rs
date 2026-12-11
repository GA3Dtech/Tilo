//! Sauvegarde personnelle, chiffrée par une phrase secrète.
//!
//! Elle contient ce qu'on ne peut pas retrouver ailleurs : l'identité (la clé), les
//! contacts et leurs groupes, les parrainages, mes propres posts (vitrine comprise),
//! les messages et les réglages. Les posts des autres se re-synchronisent tout seuls.
//! Chacun en est responsable : sans la phrase, la sauvegarde est illisible, et sans
//! sauvegarde, perdre son téléphone (sans nœud perso) fait perdre ses contacts.
//!
//! Format : `TILLEUL-SAUVEGARDE-1` + sel (16 octets) + nonce (12) + données chiffrées
//! par ChaCha20-Poly1305, avec une clé dérivée de la phrase par Argon2id.

use argon2::Argon2;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::depot::{Contact, Depot, Liste, Statut};
use crate::{CleAuteur, Compte, Erreur, Identite, Parrainage, Post, Resultat};

const ENTETE: &[u8] = b"TILLEUL-SAUVEGARDE-1";
/// Longueur minimale de la phrase secrète.
pub const PHRASE_MIN: usize = 8;

#[derive(Serialize, Deserialize)]
struct Contenu {
    secret: [u8; 32],
    nom: String,
    zone: String,
    contacts: Vec<Contact>,
    parrainages: Vec<Parrainage>,
    masques: Vec<CleAuteur>,
    restreints: Vec<CleAuteur>,
    reglages: Vec<(String, Vec<u8>)>,
    posts: Vec<(Post, Statut)>,
}

/// Ce qu'une sauvegarde contient, pour l'afficher avant de restaurer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    pub nom: String,
    pub contacts: usize,
    pub posts: usize,
}

fn cle(phrase: &str, sel: &[u8]) -> Resultat<Key> {
    let mut octets = [0u8; 32];
    Argon2::default()
        .hash_password_into(phrase.as_bytes(), sel, &mut octets)
        .map_err(|e| Erreur::Refus(format!("dérivation de clé : {e}")))?;
    Ok(Key::from(octets))
}

fn dechiffrer(octets: &[u8], phrase: &str) -> Resultat<Contenu> {
    let corps = octets
        .strip_prefix(ENTETE)
        .ok_or_else(|| Erreur::Refus("ce fichier n'est pas une sauvegarde Tilleul".into()))?;
    if corps.len() < 28 {
        return Err(Erreur::Refus("sauvegarde tronquée".into()));
    }
    let (sel, reste) = corps.split_at(16);
    let (nonce, chiffre) = reste.split_at(12);
    let clair = ChaCha20Poly1305::new(&cle(phrase, sel)?)
        .decrypt(Nonce::from_slice(nonce), chiffre)
        .map_err(|_| Erreur::Refus("phrase secrète incorrecte ou fichier abîmé".into()))?;
    Ok(postcard::from_bytes(&clair)?)
}

impl Compte {
    /// Exporte une sauvegarde chiffrée de mes données personnelles.
    pub fn sauvegarder(&self, phrase: &str) -> Resultat<Vec<u8>> {
        if phrase.chars().count() < PHRASE_MIN {
            return Err(Erreur::Refus(format!(
                "phrase secrète d'au moins {PHRASE_MIN} caractères"
            )));
        }
        let mut posts = Vec::new();
        for post in self.mes_posts()? {
            if let Some(statut) = self.depot.statut(&post.id())? {
                posts.push((post, statut));
            }
        }
        let contenu = Contenu {
            secret: self.identite.secret(),
            nom: self.identite.nom.clone(),
            zone: self.identite.zone.clone(),
            contacts: self.contacts()?,
            parrainages: self.parrainages_recus()?,
            masques: self.liste(Liste::Masques)?,
            restreints: self.liste(Liste::Restreints)?,
            reglages: self.depot.reglages("")?,
            posts,
        };
        let clair = postcard::to_stdvec(&contenu)?;
        let mut sel = [0u8; 16];
        let mut nonce = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut sel);
        rand::thread_rng().fill_bytes(&mut nonce);
        let chiffre = ChaCha20Poly1305::new(&cle(phrase, &sel)?)
            .encrypt(Nonce::from_slice(&nonce), clair.as_slice())
            .map_err(|_| Erreur::Refus("chiffrement impossible".into()))?;
        Ok([ENTETE, &sel, &nonce, &chiffre].concat())
    }

    /// Lit une sauvegarde sans rien restaurer.
    pub fn lire_sauvegarde(octets: &[u8], phrase: &str) -> Resultat<Resume> {
        let c = dechiffrer(octets, phrase)?;
        Ok(Resume {
            nom: c.nom,
            contacts: c.contacts.len(),
            posts: c.posts.len(),
        })
    }

    /// Recrée le compte à partir d'une sauvegarde, dans un dépôt neuf.
    pub fn restaurer(mut depot: Box<dyn Depot>, octets: &[u8], phrase: &str) -> Resultat<Compte> {
        let c = dechiffrer(octets, phrase)?;
        let identite = Identite::depuis_octets(&c.secret, c.nom, c.zone);
        depot.enregistrer_identite(&identite)?;
        for contact in &c.contacts {
            depot.enregistrer_contact(contact)?;
        }
        for p in &c.parrainages {
            depot.ajouter_parrainage_recu(p)?;
        }
        for cle in &c.masques {
            depot.modifier_liste(Liste::Masques, cle, true)?;
        }
        for cle in &c.restreints {
            depot.modifier_liste(Liste::Restreints, cle, true)?;
        }
        for (cle, valeur) in &c.reglages {
            depot.definir_reglage(cle, Some(valeur))?;
        }
        let moi = identite.cle_publique();
        for (post, statut) in &c.posts {
            depot.inserer_post(post)?;
            depot.definir_statut(&post.id(), Some(*statut))?;
            depot.avancer_curseur(&moi, post.contenu.sequence)?;
        }
        Compte::ouvrir(depot)
    }
}
