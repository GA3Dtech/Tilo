//! Personal backup (`sauvegarde`), encrypted with a passphrase.
//!
//! It holds what cannot be recovered elsewhere: the identity (the key), the
//! contacts and their groups, the sponsorships, my own posts (showcase included),
//! the messages and the settings. Other people's posts re-synchronise by themselves.
//! Everyone is responsible for their own: without the passphrase, the backup is unreadable, and without a
//! backup, losing your phone (without a personal node) means losing your contacts.
//!
//! Format 2: `TILO-SAUVEGARDE-2` + Argon2id parameters (memory in KiB, iterations,
//! parallelism: three u32, little endian) + salt (16 bytes) + nonce (12) + data encrypted
//! with ChaCha20-Poly1305, using a key derived from the passphrase with Argon2id.
//! The parameters are in the header so they can be raised later without breaking old files
//! (security brief P1-5). Format 1 (`TILO-SAUVEGARDE-1`, Argon2 defaults) is still read.
//!
//! A backup file can be attacked offline without any limit on attempts: weak passphrases are
//! refused, and `phrase_generee` proposes a strong one.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::depot::{Contact, Depot, Liste, Statut};
use crate::{CleAuteur, Compte, Erreur, Identite, Parrainage, Post, Resultat};

const ENTETE_V1: &[u8] = b"TILO-SAUVEGARDE-1";
const ENTETE: &[u8] = b"TILO-SAUVEGARDE-2";
/// Minimum length of the passphrase, in characters.
pub const PHRASE_MIN: usize = 16;
/// Minimum number of words in the passphrase.
pub const PHRASE_MOTS_MIN: usize = 3;
/// Argon2id cost for new backups: 64 MiB, 3 iterations, 1 lane.
pub const ARGON2_MEMOIRE_KIB: u32 = 64 * 1024;
pub const ARGON2_ITERATIONS: u32 = 3;
pub const ARGON2_PARALLELISME: u32 = 1;
/// Highest cost accepted when reading a file (a forged header must not exhaust memory).
const ARGON2_MEMOIRE_MAX_KIB: u32 = 1024 * 1024;
const ARGON2_ITERATIONS_MAX: u32 = 16;

/// Is this passphrase strong enough? At least `PHRASE_MIN` characters, `PHRASE_MOTS_MIN`
/// words and some variety. Returns the reason when it is not (French, shown as is).
pub fn verifier_phrase(phrase: &str) -> Resultat<()> {
    let mots = phrase
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '.')
        .filter(|m| m.chars().count() >= 2)
        .count();
    let mut distincts: Vec<char> = phrase.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    distincts.sort();
    distincts.dedup();
    if phrase.chars().count() < PHRASE_MIN || mots < PHRASE_MOTS_MIN || distincts.len() < 6 {
        return Err(Erreur::Refus(format!(
            "phrase secrète trop faible : au moins {PHRASE_MIN} caractères et {PHRASE_MOTS_MIN} mots, ou utilisez une phrase générée"
        )));
    }
    Ok(())
}

/// A strong passphrase to write down: six pronounceable groups of four letters
/// (about 75 bits), language-neutral, for example `bako-tifu-meri-sona-pule-gavi`.
pub fn phrase_generee() -> String {
    const CONSONNES: &[u8] = b"bdfgklmnprstvz";
    const VOYELLES: &[u8] = b"aeiou";
    let mut rng = rand::thread_rng();
    let mut lettre = |l: &[u8]| l[(rng.next_u32() as usize) % l.len()] as char;
    (0..6)
        .map(|_| {
            let mut g = String::new();
            for _ in 0..2 {
                g.push(lettre(CONSONNES));
                g.push(lettre(VOYELLES));
            }
            g
        })
        .collect::<Vec<_>>()
        .join("-")
}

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

/// Content of backups written before the proof of meeting (0.7): contacts without their
/// signed meeting, sponsorships in the `tilo/parrainage/1` format. Read so that nobody loses
/// their account and contacts; the old sponsorships no longer verify and are dropped, and the
/// contacts "met" then become "met, to confirm".
#[derive(Deserialize)]
struct ContenuAncien {
    secret: [u8; 32],
    nom: String,
    zone: String,
    contacts: Vec<ContactAncien>,
    _parrainages: Vec<ParrainageAncien>,
    masques: Vec<CleAuteur>,
    restreints: Vec<CleAuteur>,
    reglages: Vec<(String, Vec<u8>)>,
    posts: Vec<(Post, Statut)>,
}

#[derive(Deserialize)]
struct ContactAncien {
    cle: CleAuteur,
    nom: String,
    zone: String,
    adresse_reseau: Option<String>,
    _parrainages: Vec<ParrainageAncien>,
    groupe: Option<crate::Groupe>,
    niveau: u8,
    en_pause: bool,
    rencontre_en_vrai: bool,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct ParrainageAncien {
    parrain: CleAuteur,
    nom_parrain: String,
    filleul: CleAuteur,
    nom_filleul: String,
    horodatage: u64,
    signature: crate::Signature,
}

impl From<ContenuAncien> for Contenu {
    fn from(a: ContenuAncien) -> Self {
        Contenu {
            secret: a.secret,
            nom: a.nom,
            zone: a.zone,
            contacts: a
                .contacts
                .into_iter()
                .map(|c| Contact {
                    cle: c.cle,
                    nom: c.nom,
                    zone: c.zone,
                    adresse_reseau: c.adresse_reseau,
                    parrainages: vec![],
                    groupe: c.groupe,
                    niveau: c.niveau,
                    en_pause: c.en_pause,
                    rencontre_en_vrai: c.rencontre_en_vrai,
                    rencontre: None,
                })
                .collect(),
            parrainages: vec![],
            masques: a.masques,
            restreints: a.restreints,
            reglages: a.reglages,
            posts: a.posts,
        }
    }
}

/// What a backup contains, to display before restoring.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    pub nom: String,
    pub contacts: usize,
    pub posts: usize,
}

fn cle(phrase: &str, sel: &[u8], parametres: Option<(u32, u32, u32)>) -> Resultat<Key> {
    let mut octets = [0u8; 32];
    let argon = match parametres {
        None => Argon2::default(),
        Some((m, t, p)) => Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(m, t, p, Some(32)).map_err(|e| Erreur::Refus(format!("paramètres : {e}")))?,
        ),
    };
    argon
        .hash_password_into(phrase.as_bytes(), sel, &mut octets)
        .map_err(|e| Erreur::Refus(format!("dérivation de clé : {e}")))?;
    Ok(Key::from(octets))
}

fn dechiffrer(octets: &[u8], phrase: &str) -> Resultat<Contenu> {
    let tronquee = || Erreur::Refus("sauvegarde tronquée".into());
    let (corps, parametres) = if let Some(corps) = octets.strip_prefix(ENTETE) {
        if corps.len() < 12 {
            return Err(tronquee());
        }
        let u = |i: usize| u32::from_le_bytes(corps[i..i + 4].try_into().unwrap_or_default());
        let (m, t, p) = (u(0), u(4), u(8));
        if m > ARGON2_MEMOIRE_MAX_KIB || t > ARGON2_ITERATIONS_MAX || p == 0 || p > 16 {
            return Err(Erreur::Refus("paramètres de sauvegarde invalides".into()));
        }
        (&corps[12..], Some((m, t, p)))
    } else if let Some(corps) = octets.strip_prefix(ENTETE_V1) {
        (corps, None)
    } else {
        return Err(Erreur::Refus("ce fichier n'est pas une sauvegarde Tilo".into()));
    };
    if corps.len() < 28 {
        return Err(tronquee());
    }
    let (sel, reste) = corps.split_at(16);
    let (nonce, chiffre) = reste.split_at(12);
    let clair = ChaCha20Poly1305::new(&cle(phrase, sel, parametres)?)
        .decrypt(Nonce::from_slice(nonce), chiffre)
        .map_err(|_| Erreur::Refus("phrase secrète incorrecte ou fichier abîmé".into()))?;
    match postcard::from_bytes::<Contenu>(&clair) {
        Ok(contenu) => Ok(contenu),
        Err(e) => postcard::from_bytes::<ContenuAncien>(&clair)
            .map(Contenu::from)
            .map_err(|_| e.into()),
    }
}

fn chiffrer(clair: &[u8], phrase: &str) -> Resultat<Vec<u8>> {
    let mut sel = [0u8; 16];
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut sel);
    rand::thread_rng().fill_bytes(&mut nonce);
    let parametres = (ARGON2_MEMOIRE_KIB, ARGON2_ITERATIONS, ARGON2_PARALLELISME);
    let chiffre = ChaCha20Poly1305::new(&cle(phrase, &sel, Some(parametres))?)
        .encrypt(Nonce::from_slice(&nonce), clair)
        .map_err(|_| Erreur::Refus("chiffrement impossible".into()))?;
    let (m, t, p) = parametres;
    Ok([ENTETE, &m.to_le_bytes(), &t.to_le_bytes(), &p.to_le_bytes(), &sel, &nonce, &chiffre].concat())
}

impl Compte {
    /// Exports an encrypted backup of my personal data.
    pub fn sauvegarder(&self, phrase: &str) -> Resultat<Vec<u8>> {
        verifier_phrase(phrase)?;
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
        chiffrer(&postcard::to_stdvec(&contenu)?, phrase)
    }

    /// Reads a backup without restoring anything.
    pub fn lire_sauvegarde(octets: &[u8], phrase: &str) -> Resultat<Resume> {
        let c = dechiffrer(octets, phrase)?;
        Ok(Resume {
            nom: c.nom,
            contacts: c.contacts.len(),
            posts: c.posts.len(),
        })
    }

    /// Recreates the account from a backup, in a fresh store.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_faibles_refusees() {
        for faible in ["court", "motdepasse12345678", "aaaa aaaa aaaa aaaa", "12345678 1234"] {
            assert!(verifier_phrase(faible).is_err(), "{faible}");
        }
        assert!(verifier_phrase("tilleul en fleur").is_ok());
        let g = phrase_generee();
        assert!(verifier_phrase(&g).is_ok(), "{g}");
        assert_ne!(g, phrase_generee());
    }

    #[test]
    fn parametres_ecrits_dans_l_entete() {
        let compte = crate::Compte::creer(Box::new(crate::StockageMemoire::nouveau()), "Alice", 46.5, 6.6).unwrap();
        let octets = compte.sauvegarder("tilleul en fleur").unwrap();
        assert!(octets.starts_with(ENTETE));
        let u = |i: usize| u32::from_le_bytes(octets[ENTETE.len() + i..ENTETE.len() + i + 4].try_into().unwrap());
        assert_eq!((u(0), u(4), u(8)), (ARGON2_MEMOIRE_KIB, ARGON2_ITERATIONS, ARGON2_PARALLELISME));
        // A forged header asking for absurd memory is refused before any derivation.
        let mut forge = octets.clone();
        forge[ENTETE.len()..ENTETE.len() + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(crate::Compte::lire_sauvegarde(&forge, "tilleul en fleur").is_err());
    }

    /// A backup from before the proof of meeting restores the account and the contacts:
    /// "met" contacts become "met, to confirm", the old sponsorships are dropped.
    #[test]
    fn sauvegarde_d_avant_la_preuve_de_rencontre() {
        use crate::{Groupe, Identite, Signature};
        #[derive(Serialize)]
        struct P0 {
            parrain: CleAuteur,
            nom_parrain: String,
            filleul: CleAuteur,
            nom_filleul: String,
            horodatage: u64,
            signature: Signature,
        }
        #[derive(Serialize)]
        struct C0 {
            cle: CleAuteur,
            nom: String,
            zone: String,
            adresse_reseau: Option<String>,
            parrainages: Vec<P0>,
            groupe: Option<Groupe>,
            niveau: u8,
            en_pause: bool,
            rencontre_en_vrai: bool,
        }
        let alice = Identite::generer("Alice", 46.5, 6.6).unwrap();
        let bob = Identite::generer("Bob", 46.5, 6.6).unwrap();
        let p0 = || P0 {
            parrain: alice.cle_publique(),
            nom_parrain: "Alice".into(),
            filleul: bob.cle_publique(),
            nom_filleul: "Bob".into(),
            horodatage: 1,
            signature: Signature::from_bytes(&[0; 64]),
        };
        let ancien = (
            alice.secret(),
            "Alice".to_string(),
            alice.zone.clone(),
            vec![C0 {
                cle: bob.cle_publique(),
                nom: "Bob".into(),
                zone: bob.zone.clone(),
                adresse_reseau: None,
                parrainages: vec![p0()],
                groupe: Some(Groupe::Famille),
                niveau: 1,
                en_pause: false,
                rencontre_en_vrai: true,
            }],
            vec![p0()],
            Vec::<CleAuteur>::new(),
            Vec::<CleAuteur>::new(),
            Vec::<(String, Vec<u8>)>::new(),
            Vec::<(Post, Statut)>::new(),
        );
        let octets = chiffrer(&postcard::to_stdvec(&ancien).unwrap(), "tilleul en fleur").unwrap();
        let compte =
            crate::Compte::restaurer(Box::new(crate::StockageMemoire::nouveau()), &octets, "tilleul en fleur").unwrap();
        assert_eq!(compte.cle(), alice.cle_publique());
        let c = compte.contact(&bob.cle_publique()).unwrap().unwrap();
        assert!(c.a_confirmer() && c.parrainages.is_empty());
        assert_eq!(c.groupe, Some(Groupe::Famille));
    }

}
