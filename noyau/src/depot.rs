//! Where an account's data lives. Two implementations:
//! - `StockageSqlite` (mobile, personal node), in `stockage.rs`;
//! - `StockageMemoire` (browser, simulation, tests), here.
//!
//! The store (`dépôt`) does no verification: it is `Compte` that decides what to put in it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{CleAuteur, Groupe, Identite, Manifeste, Parrainage, Post, Resultat};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub adresse_reseau: Option<String>,
    /// Sponsorships received by this contact: "sponsored by …".
    pub parrainages: Vec<Parrainage>,
    /// Where I filed them: group and level (1 = close, 3 = more distant).
    pub groupe: Option<Groupe>,
    pub niveau: u8,
    /// Their profile is paused: nothing from them is visible.
    pub en_pause: bool,
    /// Met in person: either proven by `rencontre`, or declared before 0.7 and still to be
    /// confirmed (see `a_confirmer`). Kept for storage, recomputed on load.
    /// `false`: known online (via a topic or an `inv2` invitation), not yet met in person.
    pub rencontre_en_vrai: bool,
    /// The meeting signed by both of us (proof of meeting, security brief P0-4).
    pub rencontre: Option<crate::Rencontre>,
}

impl Contact {
    pub fn nouveau(cle: CleAuteur, nom: String, zone: String) -> Self {
        Contact {
            cle,
            nom,
            zone,
            adresse_reseau: None,
            parrainages: vec![],
            groupe: None,
            niveau: 3,
            en_pause: false,
            rencontre_en_vrai: false,
            rencontre: None,
        }
    }

    /// Met in person, with a signed meeting: the only "met" that counts for sponsoring and
    /// for sponsorship points.
    pub fn rencontre_prouvee(&self) -> bool {
        self.rencontre.is_some()
    }

    /// "Met (before 0.7, to confirm)": kept in groups and feeds, but cannot be sponsored and
    /// counts as no evidence until a meeting is signed at the next encounter.
    pub fn a_confirmer(&self) -> bool {
        self.rencontre_en_vrai && self.rencontre.is_none()
    }
}

/// Personal protection lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Liste {
    /// Their posts are no longer downloaded and no longer displayed (they do not know).
    Masques,
    /// I no longer send them anything and what they already have disappears (to them, I look inactive).
    Restreints,
}

/// State of my own posts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Statut {
    Actif,
    /// Kept in the showcase: escapes expiration.
    Vitrine,
    /// Suspended by me: invisible to others, can be reactivated.
    Suspendu,
    /// Suspended while a report is being reviewed: only the sponsors can lift it.
    Moderation,
}

impl Statut {
    pub fn visible(&self) -> bool {
        matches!(self, Statut::Actif | Statut::Vitrine)
    }
}

pub trait Depot: Send {
    fn identite(&self) -> Resultat<Option<Identite>>;
    fn enregistrer_identite(&mut self, identite: &Identite) -> Resultat<()>;

    fn parrainages_recus(&self) -> Resultat<Vec<Parrainage>>;
    fn ajouter_parrainage_recu(&mut self, parrainage: &Parrainage) -> Resultat<()>;

    fn enregistrer_contact(&mut self, contact: &Contact) -> Resultat<()>;
    fn retirer_contact(&mut self, cle: &CleAuteur) -> Resultat<()>;
    fn contacts(&self) -> Resultat<Vec<Contact>>;
    fn contact(&self, cle: &CleAuteur) -> Resultat<Option<Contact>>;

    /// Adds a post. Returns `false` if it was already there.
    fn inserer_post(&mut self, post: &Post) -> Resultat<bool>;
    fn supprimer_post(&mut self, id: &str) -> Resultat<()>;
    fn post(&self, id: &str) -> Resultat<Option<Post>>;
    /// Most recent posts first.
    fn posts(&self, limite: usize) -> Resultat<Vec<Post>>;

    /// Counter for the sequence numbers of my posts.
    fn curseur(&self, auteur: &CleAuteur) -> Resultat<u64>;
    fn avancer_curseur(&mut self, auteur: &CleAuteur, sequence: u64) -> Resultat<()>;

    /// Status of my own posts.
    fn statut(&self, id: &str) -> Resultat<Option<Statut>>;
    fn definir_statut(&mut self, id: &str, statut: Option<Statut>) -> Resultat<()>;
    fn statuts(&self) -> Resultat<Vec<(String, Statut)>>;

    /// Latest manifest received from each contact.
    fn manifeste(&self, auteur: &CleAuteur) -> Resultat<Option<Manifeste>>;
    fn enregistrer_manifeste(&mut self, manifeste: &Manifeste) -> Resultat<()>;

    fn liste(&self, liste: Liste) -> Resultat<Vec<CleAuteur>>;
    fn modifier_liste(&mut self, liste: Liste, cle: &CleAuteur, present: bool) -> Resultat<()>;

    /// Small local settings (paused profile, etc.).
    fn reglage(&self, cle: &str) -> Resultat<Option<Vec<u8>>>;
    fn definir_reglage(&mut self, cle: &str, valeur: Option<&[u8]>) -> Resultat<()>;
    /// All the settings whose key starts with `prefixe` (backup, personal node).
    fn reglages(&self, prefixe: &str) -> Resultat<Vec<(String, Vec<u8>)>>;
}

/// In-memory store: everything disappears on close.
#[derive(Default)]
pub struct StockageMemoire {
    identite: Option<Identite>,
    parrainages: Vec<Parrainage>,
    contacts: BTreeMap<CleAuteur, Contact>,
    posts: BTreeMap<String, Post>,
    curseurs: BTreeMap<CleAuteur, u64>,
    statuts: BTreeMap<String, Statut>,
    manifestes: BTreeMap<CleAuteur, Manifeste>,
    listes: BTreeSet<(Liste, CleAuteur)>,
    reglages: BTreeMap<String, Vec<u8>>,
}

impl StockageMemoire {
    pub fn nouveau() -> Self {
        Self::default()
    }
}

impl Depot for StockageMemoire {
    fn identite(&self) -> Resultat<Option<Identite>> {
        Ok(self.identite.clone())
    }

    fn enregistrer_identite(&mut self, identite: &Identite) -> Resultat<()> {
        self.identite = Some(identite.clone());
        Ok(())
    }

    fn parrainages_recus(&self) -> Resultat<Vec<Parrainage>> {
        Ok(self.parrainages.clone())
    }

    fn ajouter_parrainage_recu(&mut self, parrainage: &Parrainage) -> Resultat<()> {
        if !self
            .parrainages
            .iter()
            .any(|p| p.contenu.parrain == parrainage.contenu.parrain)
        {
            self.parrainages.push(parrainage.clone());
        }
        Ok(())
    }

    fn enregistrer_contact(&mut self, contact: &Contact) -> Resultat<()> {
        self.contacts.insert(contact.cle, contact.clone());
        Ok(())
    }

    fn retirer_contact(&mut self, cle: &CleAuteur) -> Resultat<()> {
        self.contacts.remove(cle);
        Ok(())
    }

    fn contacts(&self) -> Resultat<Vec<Contact>> {
        let mut liste: Vec<Contact> = self.contacts.values().cloned().collect();
        liste.sort_by(|a, b| a.nom.cmp(&b.nom));
        Ok(liste)
    }

    fn contact(&self, cle: &CleAuteur) -> Resultat<Option<Contact>> {
        Ok(self.contacts.get(cle).cloned())
    }

    fn inserer_post(&mut self, post: &Post) -> Resultat<bool> {
        let id = post.id();
        if self.posts.contains_key(&id) {
            return Ok(false);
        }
        self.posts.insert(id, post.clone());
        Ok(true)
    }

    fn supprimer_post(&mut self, id: &str) -> Resultat<()> {
        self.posts.remove(id);
        Ok(())
    }

    fn post(&self, id: &str) -> Resultat<Option<Post>> {
        Ok(self.posts.get(id).cloned())
    }

    fn posts(&self, limite: usize) -> Resultat<Vec<Post>> {
        let mut tous: Vec<Post> = self.posts.values().cloned().collect();
        tous.sort_by_key(|p| std::cmp::Reverse(p.contenu.horodatage));
        tous.truncate(limite);
        Ok(tous)
    }

    fn curseur(&self, auteur: &CleAuteur) -> Resultat<u64> {
        Ok(self.curseurs.get(auteur).copied().unwrap_or(0))
    }

    fn avancer_curseur(&mut self, auteur: &CleAuteur, sequence: u64) -> Resultat<()> {
        let courant = self.curseurs.entry(*auteur).or_insert(0);
        *courant = (*courant).max(sequence);
        Ok(())
    }

    fn statut(&self, id: &str) -> Resultat<Option<Statut>> {
        Ok(self.statuts.get(id).copied())
    }

    fn definir_statut(&mut self, id: &str, statut: Option<Statut>) -> Resultat<()> {
        match statut {
            Some(s) => self.statuts.insert(id.to_string(), s),
            None => self.statuts.remove(id),
        };
        Ok(())
    }

    fn statuts(&self) -> Resultat<Vec<(String, Statut)>> {
        Ok(self.statuts.iter().map(|(i, s)| (i.clone(), *s)).collect())
    }

    fn manifeste(&self, auteur: &CleAuteur) -> Resultat<Option<Manifeste>> {
        Ok(self.manifestes.get(auteur).cloned())
    }

    fn enregistrer_manifeste(&mut self, manifeste: &Manifeste) -> Resultat<()> {
        self.manifestes.insert(manifeste.contenu.auteur, manifeste.clone());
        Ok(())
    }

    fn liste(&self, liste: Liste) -> Resultat<Vec<CleAuteur>> {
        Ok(self
            .listes
            .iter()
            .filter(|(l, _)| *l == liste)
            .map(|(_, c)| *c)
            .collect())
    }

    fn modifier_liste(&mut self, liste: Liste, cle: &CleAuteur, present: bool) -> Resultat<()> {
        if present {
            self.listes.insert((liste, *cle));
        } else {
            self.listes.remove(&(liste, *cle));
        }
        Ok(())
    }

    fn reglage(&self, cle: &str) -> Resultat<Option<Vec<u8>>> {
        Ok(self.reglages.get(cle).cloned())
    }

    fn definir_reglage(&mut self, cle: &str, valeur: Option<&[u8]>) -> Resultat<()> {
        match valeur {
            Some(v) => self.reglages.insert(cle.to_string(), v.to_vec()),
            None => self.reglages.remove(cle),
        };
        Ok(())
    }

    fn reglages(&self, prefixe: &str) -> Resultat<Vec<(String, Vec<u8>)>> {
        Ok(self
            .reglages
            .iter()
            .filter(|(c, _)| c.starts_with(prefixe))
            .map(|(c, v)| (c.clone(), v.clone()))
            .collect())
    }
}
