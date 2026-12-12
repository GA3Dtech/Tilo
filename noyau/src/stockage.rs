//! Local SQLite storage (mobile, personal node). The data stays on the device.
//! Prototype: unencrypted database. The next version will switch to SQLCipher.

use rusqlite::{params, Connection, OptionalExtension};

use crate::depot::{Contact, Depot, Liste, Statut};
use crate::{CleAuteur, Erreur, Groupe, Identite, Manifeste, Parrainage, Post, Resultat};

pub struct StockageSqlite {
    base: Connection,
}

/// Schema version. Version 3 introduced manifests, statuses, groups and levels; version 4
/// adds the language and kind of publications. On upgrade from before 4, the posts and contacts
/// of previous prototypes are erased (incompatible format), the account is kept.
/// Version 5 (0.7) adds the signed meeting of each contact (proof of meeting); contacts are
/// kept, those marked "met" become "met, to confirm". Sponsorships from before (format
/// `tilo/parrainage/1`, no meeting) no longer verify and are dropped: they must be given again.
const VERSION_SCHEMA: i64 = 5;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS identite (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    secret BLOB NOT NULL,
    nom TEXT NOT NULL,
    zone TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS contacts (
    cle BLOB PRIMARY KEY,
    nom TEXT NOT NULL,
    zone TEXT NOT NULL,
    adresse TEXT,
    parrainages BLOB NOT NULL,
    groupe INTEGER,
    niveau INTEGER NOT NULL,
    en_pause INTEGER NOT NULL,
    en_vrai INTEGER NOT NULL,
    rencontre BLOB
);
CREATE TABLE IF NOT EXISTS posts (
    id TEXT PRIMARY KEY,
    auteur BLOB NOT NULL,
    sequence INTEGER NOT NULL,
    horodatage INTEGER NOT NULL,
    brut BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS posts_par_date ON posts (horodatage DESC);
CREATE INDEX IF NOT EXISTS posts_par_auteur ON posts (auteur, sequence);
CREATE TABLE IF NOT EXISTS parrainages_recus (parrain BLOB PRIMARY KEY, brut BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS curseurs (auteur BLOB PRIMARY KEY, sequence INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS statuts (id TEXT PRIMARY KEY, statut INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS manifestes (auteur BLOB PRIMARY KEY, brut BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS reglages (cle TEXT PRIMARY KEY, valeur BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS listes (liste INTEGER NOT NULL, cle BLOB NOT NULL, PRIMARY KEY (liste, cle));
";

impl StockageSqlite {
    pub fn ouvrir(chemin: &str) -> Resultat<Self> {
        let base = Connection::open(chemin)?;
        base.pragma_update(None, "journal_mode", "WAL")?;
        Self::preparer(base)
    }

    pub fn en_memoire() -> Resultat<Self> {
        Self::preparer(Connection::open_in_memory()?)
    }

    fn preparer(base: Connection) -> Resultat<Self> {
        let version: i64 = base.query_row("PRAGMA user_version", [], |l| l.get(0))?;
        if version < 4 {
            base.execute_batch(
                "DROP TABLE IF EXISTS posts; DROP TABLE IF EXISTS contacts; DROP TABLE IF EXISTS vitrines; DROP TABLE IF EXISTS curseurs;",
            )?;
        } else if version == 4 {
            base.execute_batch(
                "ALTER TABLE contacts ADD COLUMN rencontre BLOB;
                 UPDATE contacts SET parrainages = x'00';
                 DROP TABLE IF EXISTS parrainages_recus;",
            )?;
        }
        base.execute_batch(SCHEMA)?;
        base.pragma_update(None, "user_version", VERSION_SCHEMA)?;
        Ok(StockageSqlite { base })
    }

    fn posts_requete(&self, sql: &str, parametres: &[&dyn rusqlite::ToSql]) -> Resultat<Vec<Post>> {
        let mut requete = self.base.prepare(sql)?;
        let lignes = requete.query_map(parametres, |l| l.get::<_, Vec<u8>>(0))?;
        let mut posts = Vec::new();
        for brut in lignes {
            posts.push(Post::decoder(&brut?)?);
        }
        Ok(posts)
    }
}

fn cle(octets: Vec<u8>) -> Option<CleAuteur> {
    <[u8; 32]>::try_from(octets).ok().map(CleAuteur)
}

fn groupe_code(g: Groupe) -> i64 {
    Groupe::TOUS.iter().position(|x| *x == g).unwrap_or(3) as i64
}

fn groupe_depuis(code: i64) -> Option<Groupe> {
    Groupe::TOUS.get(code as usize).copied()
}

fn statut_code(s: Statut) -> i64 {
    match s {
        Statut::Actif => 1,
        Statut::Vitrine => 2,
        Statut::Suspendu => 3,
        Statut::Moderation => 4,
    }
}

fn statut_depuis(code: i64) -> Option<Statut> {
    match code {
        1 => Some(Statut::Actif),
        2 => Some(Statut::Vitrine),
        3 => Some(Statut::Suspendu),
        4 => Some(Statut::Moderation),
        _ => None,
    }
}

fn liste_code(liste: Liste) -> i64 {
    match liste {
        Liste::Masques => 1,
        Liste::Restreints => 2,
    }
}

impl Depot for StockageSqlite {
    fn identite(&self) -> Resultat<Option<Identite>> {
        self.base
            .query_row("SELECT secret, nom, zone FROM identite WHERE id = 1", [], |l| {
                Ok((l.get::<_, Vec<u8>>(0)?, l.get::<_, String>(1)?, l.get::<_, String>(2)?))
            })
            .optional()?
            .map(|(secret, nom, zone)| {
                let secret: [u8; 32] = secret.try_into().map_err(|_| Erreur::PasDIdentite)?;
                Ok(Identite::depuis_octets(&secret, nom, zone))
            })
            .transpose()
    }

    fn enregistrer_identite(&mut self, identite: &Identite) -> Resultat<()> {
        self.base.execute(
            "INSERT OR REPLACE INTO identite (id, secret, nom, zone) VALUES (1, ?1, ?2, ?3)",
            params![identite.secret().to_vec(), identite.nom, identite.zone],
        )?;
        Ok(())
    }

    fn parrainages_recus(&self) -> Resultat<Vec<Parrainage>> {
        let mut requete = self.base.prepare("SELECT brut FROM parrainages_recus")?;
        let lignes = requete.query_map([], |l| l.get::<_, Vec<u8>>(0))?;
        let mut liste = Vec::new();
        for brut in lignes {
            liste.push(postcard::from_bytes(&brut?)?);
        }
        Ok(liste)
    }

    fn ajouter_parrainage_recu(&mut self, parrainage: &Parrainage) -> Resultat<()> {
        self.base.execute(
            "INSERT OR REPLACE INTO parrainages_recus (parrain, brut) VALUES (?1, ?2)",
            params![parrainage.contenu.parrain.0.to_vec(), postcard::to_stdvec(parrainage)?],
        )?;
        Ok(())
    }

    fn enregistrer_contact(&mut self, contact: &Contact) -> Resultat<()> {
        self.base.execute(
            "INSERT OR REPLACE INTO contacts (cle, nom, zone, adresse, parrainages, groupe, niveau, en_pause, en_vrai, rencontre)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                contact.cle.0.to_vec(),
                contact.nom,
                contact.zone,
                contact.adresse_reseau,
                postcard::to_stdvec(&contact.parrainages)?,
                contact.groupe.map(groupe_code),
                contact.niveau as i64,
                contact.en_pause as i64,
                contact.rencontre_en_vrai as i64,
                contact.rencontre.as_ref().map(postcard::to_stdvec).transpose()?
            ],
        )?;
        Ok(())
    }

    fn retirer_contact(&mut self, cle: &CleAuteur) -> Resultat<()> {
        self.base
            .execute("DELETE FROM contacts WHERE cle = ?1", [cle.0.to_vec()])?;
        Ok(())
    }

    fn contacts(&self) -> Resultat<Vec<Contact>> {
        let mut requete = self.base.prepare(
            "SELECT cle, nom, zone, adresse, parrainages, groupe, niveau, en_pause, en_vrai, rencontre FROM contacts ORDER BY nom",
        )?;
        let lignes = requete.query_map([], |l| {
            Ok((
                l.get::<_, Vec<u8>>(0)?,
                l.get::<_, String>(1)?,
                l.get::<_, String>(2)?,
                l.get::<_, Option<String>>(3)?,
                l.get::<_, Vec<u8>>(4)?,
                l.get::<_, Option<i64>>(5)?,
                l.get::<_, i64>(6)?,
                l.get::<_, i64>(7)?,
                l.get::<_, i64>(8)?,
                l.get::<_, Option<Vec<u8>>>(9)?,
            ))
        })?;
        let mut contacts = Vec::new();
        for ligne in lignes {
            let (octets, nom, zone, adresse_reseau, parrainages, groupe, niveau, en_pause, en_vrai, rencontre) = ligne?;
            let rencontre: Option<crate::Rencontre> = rencontre.and_then(|b| postcard::from_bytes(&b).ok());
            if let Some(cle) = cle(octets) {
                contacts.push(Contact {
                    cle,
                    nom,
                    zone,
                    adresse_reseau,
                    parrainages: postcard::from_bytes(&parrainages).unwrap_or_default(),
                    groupe: groupe.and_then(groupe_depuis),
                    niveau: niveau as u8,
                    en_pause: en_pause != 0,
                    rencontre_en_vrai: en_vrai != 0 || rencontre.is_some(),
                    rencontre,
                });
            }
        }
        Ok(contacts)
    }

    fn contact(&self, cle_auteur: &CleAuteur) -> Resultat<Option<Contact>> {
        Ok(self.contacts()?.into_iter().find(|c| c.cle == *cle_auteur))
    }

    fn inserer_post(&mut self, post: &Post) -> Resultat<bool> {
        let ajoutes = self.base.execute(
            "INSERT OR IGNORE INTO posts (id, auteur, sequence, horodatage, brut) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                post.id(),
                post.contenu.auteur.0.to_vec(),
                post.contenu.sequence as i64,
                post.contenu.horodatage as i64,
                post.encoder()?
            ],
        )?;
        Ok(ajoutes == 1)
    }

    fn supprimer_post(&mut self, id: &str) -> Resultat<()> {
        self.base.execute("DELETE FROM posts WHERE id = ?1", [id])?;
        Ok(())
    }

    fn posts(&self, limite: usize) -> Resultat<Vec<Post>> {
        let limite = limite.min(i64::MAX as usize) as i64;
        self.posts_requete(
            "SELECT brut FROM posts ORDER BY horodatage DESC LIMIT ?1",
            params![limite],
        )
    }

    fn post(&self, id: &str) -> Resultat<Option<Post>> {
        Ok(self
            .posts_requete("SELECT brut FROM posts WHERE id = ?1", params![id])?
            .pop())
    }

    fn curseur(&self, auteur: &CleAuteur) -> Resultat<u64> {
        let valeur: Option<i64> = self
            .base
            .query_row(
                "SELECT sequence FROM curseurs WHERE auteur = ?1",
                [auteur.0.to_vec()],
                |l| l.get(0),
            )
            .optional()?;
        Ok(valeur.unwrap_or(0) as u64)
    }

    fn avancer_curseur(&mut self, auteur: &CleAuteur, sequence: u64) -> Resultat<()> {
        self.base.execute(
            "INSERT INTO curseurs (auteur, sequence) VALUES (?1, ?2)
             ON CONFLICT (auteur) DO UPDATE SET sequence = MAX(sequence, ?2)",
            params![auteur.0.to_vec(), sequence as i64],
        )?;
        Ok(())
    }

    fn statut(&self, id: &str) -> Resultat<Option<Statut>> {
        let code: Option<i64> = self
            .base
            .query_row("SELECT statut FROM statuts WHERE id = ?1", [id], |l| l.get(0))
            .optional()?;
        Ok(code.and_then(statut_depuis))
    }

    fn definir_statut(&mut self, id: &str, statut: Option<Statut>) -> Resultat<()> {
        match statut {
            Some(s) => self.base.execute(
                "INSERT OR REPLACE INTO statuts (id, statut) VALUES (?1, ?2)",
                params![id, statut_code(s)],
            )?,
            None => self.base.execute("DELETE FROM statuts WHERE id = ?1", [id])?,
        };
        Ok(())
    }

    fn statuts(&self) -> Resultat<Vec<(String, Statut)>> {
        let mut requete = self.base.prepare("SELECT id, statut FROM statuts")?;
        let lignes = requete.query_map([], |l| Ok((l.get::<_, String>(0)?, l.get::<_, i64>(1)?)))?;
        let mut liste = Vec::new();
        for ligne in lignes {
            let (id, code) = ligne?;
            if let Some(s) = statut_depuis(code) {
                liste.push((id, s));
            }
        }
        Ok(liste)
    }

    fn manifeste(&self, auteur: &CleAuteur) -> Resultat<Option<Manifeste>> {
        let brut: Option<Vec<u8>> = self
            .base
            .query_row(
                "SELECT brut FROM manifestes WHERE auteur = ?1",
                [auteur.0.to_vec()],
                |l| l.get(0),
            )
            .optional()?;
        brut.map(|b| postcard::from_bytes(&b).map_err(Erreur::from)).transpose()
    }

    fn enregistrer_manifeste(&mut self, manifeste: &Manifeste) -> Resultat<()> {
        self.base.execute(
            "INSERT OR REPLACE INTO manifestes (auteur, brut) VALUES (?1, ?2)",
            params![manifeste.contenu.auteur.0.to_vec(), postcard::to_stdvec(manifeste)?],
        )?;
        Ok(())
    }

    fn liste(&self, liste: Liste) -> Resultat<Vec<CleAuteur>> {
        let mut requete = self.base.prepare("SELECT cle FROM listes WHERE liste = ?1")?;
        let lignes = requete.query_map([liste_code(liste)], |l| l.get::<_, Vec<u8>>(0))?;
        let mut cles = Vec::new();
        for octets in lignes {
            if let Some(c) = cle(octets?) {
                cles.push(c);
            }
        }
        Ok(cles)
    }

    fn modifier_liste(&mut self, liste: Liste, cle_auteur: &CleAuteur, present: bool) -> Resultat<()> {
        let sql = if present {
            "INSERT OR IGNORE INTO listes (liste, cle) VALUES (?1, ?2)"
        } else {
            "DELETE FROM listes WHERE liste = ?1 AND cle = ?2"
        };
        self.base
            .execute(sql, params![liste_code(liste), cle_auteur.0.to_vec()])?;
        Ok(())
    }

    fn reglage(&self, cle: &str) -> Resultat<Option<Vec<u8>>> {
        Ok(self
            .base
            .query_row("SELECT valeur FROM reglages WHERE cle = ?1", [cle], |l| l.get(0))
            .optional()?)
    }

    fn definir_reglage(&mut self, cle: &str, valeur: Option<&[u8]>) -> Resultat<()> {
        match valeur {
            Some(v) => self.base.execute(
                "INSERT OR REPLACE INTO reglages (cle, valeur) VALUES (?1, ?2)",
                params![cle, v],
            )?,
            None => self.base.execute("DELETE FROM reglages WHERE cle = ?1", [cle])?,
        };
        Ok(())
    }

    fn reglages(&self, prefixe: &str) -> Resultat<Vec<(String, Vec<u8>)>> {
        let mut requete = self
            .base
            .prepare("SELECT cle, valeur FROM reglages WHERE substr(cle, 1, length(?1)) = ?1 ORDER BY cle")?;
        let lignes = requete.query_map([prefixe], |l| Ok((l.get(0)?, l.get(1)?)))?;
        Ok(lignes.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Audience, Compte};

    fn compte(nom: &str, lat: f64) -> Compte {
        Compte::creer(Box::new(StockageSqlite::en_memoire().unwrap()), nom, lat, 6.63).unwrap()
    }

    #[test]
    fn meme_comportement_avec_sqlite() {
        let (mut alice, mut bob) = (compte("Alice", 46.52), compte("Bob", 46.51));
        let (ia, ib) = (
            alice.invitation_brute(None).unwrap(),
            bob.invitation_brute(None).unwrap(),
        );
        alice.ajouter_invitation(&ib).unwrap();
        bob.ajouter_invitation(&ia).unwrap();
        alice.classer(&bob.cle(), Some(Groupe::Famille), 2).unwrap();
        assert_eq!(
            alice.contact(&bob.cle()).unwrap().unwrap().groupe,
            Some(Groupe::Famille)
        );
        let post = alice
            .publier("Bonjour", None, true, Audience::cercle(Groupe::Famille, 2))
            .unwrap();
        alice.basculer_vitrine(&post.id()).unwrap();
        let synchro = |bob: &mut Compte, alice: &Compte| {
            let d = bob.demande(alice.cle(), b"a", b"b").unwrap();
            bob.integrer(alice.cle(), alice.repondre(&d, b"a", b"b")).unwrap()
        };
        assert_eq!(synchro(&mut bob, &alice).nouveaux, 1);
        assert!(bob.en_vitrine(&post).unwrap());
        alice.mettre_en_pause(true).unwrap();
        assert_eq!(synchro(&mut bob, &alice).retires, 1);
        assert!(bob.contact(&alice.cle()).unwrap().unwrap().en_pause);
    }

    /// Schema 4 → 5: contacts are kept; those "met" before 0.7 become "met, to confirm".
    #[test]
    fn migration_garde_les_contacts_a_confirmer() {
        let base = Connection::open_in_memory().unwrap();
        base.execute_batch(
            "CREATE TABLE contacts (cle BLOB PRIMARY KEY, nom TEXT NOT NULL, zone TEXT NOT NULL, adresse TEXT,
             parrainages BLOB NOT NULL, groupe INTEGER, niveau INTEGER NOT NULL, en_pause INTEGER NOT NULL,
             en_vrai INTEGER NOT NULL);
             INSERT INTO contacts VALUES (x'0101010101010101010101010101010101010101010101010101010101010101',
             'Bob', 'u0k4m', NULL, x'0102', 1, 2, 0, 1);
             CREATE TABLE parrainages_recus (parrain BLOB PRIMARY KEY, brut BLOB NOT NULL);
             INSERT INTO parrainages_recus VALUES (x'01', x'0203');
             PRAGMA user_version = 4;",
        )
        .unwrap();
        let depot = StockageSqlite::preparer(base).unwrap();
        let contacts = depot.contacts().unwrap();
        assert_eq!(contacts.len(), 1);
        assert!(contacts[0].a_confirmer());
        assert_eq!(contacts[0].niveau, 2);
        assert!(contacts[0].parrainages.is_empty());
        assert!(depot.parrainages_recus().unwrap().is_empty(), "old sponsorships dropped");
    }

    #[test]
    fn la_rencontre_signee_est_gardee() {
        let (mut alice, mut bob) = (compte("Alice", 46.52), compte("Bob", 46.51));
        let (rencontre, _) = crate::rencontre::se_rencontrer(&mut alice, &mut bob).unwrap();
        let contact = alice.contact(&bob.cle()).unwrap().unwrap();
        assert_eq!(contact.rencontre, Some(rencontre));
        assert!(contact.rencontre_prouvee() && !contact.a_confirmer());
    }
}
