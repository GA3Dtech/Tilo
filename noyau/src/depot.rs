//! Où vivent les données d'un compte. Deux implémentations :
//! - `StockageSqlite` (mobile, nœud perso), dans `stockage.rs` ;
//! - `StockageMemoire` (navigateur, simulation, tests), ici.
//!
//! Le dépôt ne fait aucune vérification : c'est `Compte` qui décide quoi y mettre.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{CleAuteur, Groupe, Identite, Manifeste, Parrainage, Post, Resultat};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub adresse_reseau: Option<String>,
    /// Parrainages reçus par ce contact : « parrainé par … ».
    pub parrainages: Vec<Parrainage>,
    /// Où je l'ai rangé : groupe et niveau (1 = proche, 3 = plus éloigné).
    pub groupe: Option<Groupe>,
    pub niveau: u8,
    /// Son profil est en pause : rien de lui n'est visible.
    pub en_pause: bool,
    /// `false` : connu·e en ligne (via un sujet), pas encore rencontré·e en vrai.
    pub rencontre_en_vrai: bool,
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
            rencontre_en_vrai: true,
        }
    }
}

/// Listes personnelles de protection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Liste {
    /// On ne télécharge plus ses posts, ils ne s'affichent plus (il ne le sait pas).
    Masques,
    /// Je ne lui envoie plus rien et ce qu'il a déjà disparaît (pour lui, j'ai l'air inactif).
    Restreints,
}

/// État de mes propres posts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Statut {
    Actif,
    /// Gardé dans la vitrine : échappe à l'expiration.
    Vitrine,
    /// Suspendu par moi : invisible pour les autres, réactivable.
    Suspendu,
    /// Suspendu pendant l'examen d'un signalement : seuls les parrains peuvent le lever.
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

    /// Ajoute un post. Renvoie `false` s'il était déjà là.
    fn inserer_post(&mut self, post: &Post) -> Resultat<bool>;
    fn supprimer_post(&mut self, id: &str) -> Resultat<()>;
    fn post(&self, id: &str) -> Resultat<Option<Post>>;
    /// Posts les plus récents d'abord.
    fn posts(&self, limite: usize) -> Resultat<Vec<Post>>;

    /// Compteur des numéros de séquence de mes posts.
    fn curseur(&self, auteur: &CleAuteur) -> Resultat<u64>;
    fn avancer_curseur(&mut self, auteur: &CleAuteur, sequence: u64) -> Resultat<()>;

    /// Statut de mes propres posts.
    fn statut(&self, id: &str) -> Resultat<Option<Statut>>;
    fn definir_statut(&mut self, id: &str, statut: Option<Statut>) -> Resultat<()>;
    fn statuts(&self) -> Resultat<Vec<(String, Statut)>>;

    /// Dernier manifeste reçu de chaque contact.
    fn manifeste(&self, auteur: &CleAuteur) -> Resultat<Option<Manifeste>>;
    fn enregistrer_manifeste(&mut self, manifeste: &Manifeste) -> Resultat<()>;

    fn liste(&self, liste: Liste) -> Resultat<Vec<CleAuteur>>;
    fn modifier_liste(&mut self, liste: Liste, cle: &CleAuteur, present: bool) -> Resultat<()>;

    /// Petits réglages locaux (profil en pause, etc.).
    fn reglage(&self, cle: &str) -> Resultat<Option<Vec<u8>>>;
    fn definir_reglage(&mut self, cle: &str, valeur: Option<&[u8]>) -> Resultat<()>;
    /// Tous les réglages dont la clé commence par `prefixe` (sauvegarde, nœud perso).
    fn reglages(&self, prefixe: &str) -> Resultat<Vec<(String, Vec<u8>)>>;
}

/// Dépôt en mémoire : tout disparaît à la fermeture.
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
