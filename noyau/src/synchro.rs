//! Protocole de synchronisation, indépendant du transport.
//! Le même code sert sur mobile (via Iroh) et dans la simulation (réseau virtuel).
//!
//! 1. Le demandeur prouve son identité : il signe un message lié aux deux appareils.
//! 2. Il donne la liste des posts de cet auteur qu'il possède déjà.
//! 3. L'auteur répond par un **manifeste signé, propre à ce demandeur** : la liste
//!    exacte des posts qu'il a le droit de voir maintenant, plus ceux qui lui manquent.
//!    Tout ce qui n'y figure plus disparaît chez lui : post expiré, sorti de vitrine,
//!    modifié, suspendu, profil en pause, ou demandeur restreint.
//! 4. Dans la même réponse : ses messages directs pour le demandeur, et sa position
//!    exacte s'il la partage avec lui (famille).

use std::collections::BTreeMap;

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::limites::PERSISTANCE_DEPART_MS;
use crate::{maintenant_ms, CleAuteur, Erreur, Manifeste, MessageDirect, Parrainage, Position, Post, Resultat};

/// Validité d'une preuve d'identité, pour limiter le rejeu.
pub const PREUVE_VALIDITE_MS: u64 = 5 * 60 * 1000;
/// Nombre maximal de posts renvoyés par réponse.
pub const POSTS_PAR_REPONSE: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Demande {
    pub demandeur: CleAuteur,
    pub horodatage: u64,
    pub preuve: Signature,
    /// Auteur demandé.
    pub auteur: CleAuteur,
    /// Identifiants des posts de cet auteur que le demandeur possède déjà.
    pub connus: Vec<String>,
    /// Horodatage du dernier message direct reçu de cet auteur.
    pub messages_depuis: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum Reponse {
    Contenu {
        manifeste: Manifeste,
        posts: Vec<Post>,
        parrainages: Vec<Parrainage>,
        /// Messages directs de l'auteur au demandeur, depuis `messages_depuis`.
        messages: Vec<MessageDirect>,
        /// Position exacte, seulement pour la famille avec qui l'auteur la partage.
        position: Option<Position>,
    },
    Refus(String),
}

/// Ce qu'on prouve en signant : « moi, demandeur, je parle à cet appareil, maintenant ».
pub fn message_preuve(contexte_serveur: &[u8], contexte_demandeur: &[u8], horodatage: u64) -> Vec<u8> {
    let mut message = b"reseau-local/preuve/2".to_vec();
    for partie in [contexte_serveur, contexte_demandeur] {
        message.extend_from_slice(&(partie.len() as u32).to_be_bytes());
        message.extend_from_slice(partie);
    }
    message.extend_from_slice(&horodatage.to_be_bytes());
    message
}

/// Niveau d'accès d'un demandeur.
pub enum Acces {
    Refuse(&'static str),
    /// Restreint : il reçoit un manifeste vide, comme si rien n'était publié.
    Muet,
    Autorise,
}

/// Quelque chose qui peut répondre au nom d'un auteur : son téléphone, son nœud
/// perso (même identité), ou un relais qui l'héberge temporairement.
pub trait Source {
    fn proprietaire(&self) -> CleAuteur;
    fn acces(&self, demandeur: &CleAuteur) -> Resultat<Acces>;
    /// Manifeste signé pour ce demandeur (vide s'il est muet).
    fn manifeste_pour(&self, demandeur: &CleAuteur, muet: bool) -> Resultat<Manifeste>;
    fn post(&self, id: &str) -> Resultat<Option<Post>>;
    fn parrainages(&self) -> Resultat<Vec<Parrainage>>;
    /// Messages directs pour ce demandeur (aucun par défaut : un relais n'en transporte pas).
    fn messages_pour(&self, _demandeur: &CleAuteur, _depuis: u64) -> Resultat<Vec<MessageDirect>> {
        Ok(vec![])
    }
    fn position_pour(&self, _demandeur: &CleAuteur) -> Resultat<Option<Position>> {
        Ok(None)
    }
}

/// Répond à une demande, quel que soit le transport.
pub fn repondre(source: &dyn Source, demande: &Demande, contexte_serveur: &[u8], contexte_demandeur: &[u8]) -> Reponse {
    match repondre_ou_erreur(source, demande, contexte_serveur, contexte_demandeur) {
        Ok(reponse) => reponse,
        Err(e) => Reponse::Refus(e.to_string()),
    }
}

fn repondre_ou_erreur(
    source: &dyn Source,
    demande: &Demande,
    contexte_serveur: &[u8],
    contexte_demandeur: &[u8],
) -> Resultat<Reponse> {
    if maintenant_ms().abs_diff(demande.horodatage) > PREUVE_VALIDITE_MS {
        return Err(Erreur::Refus("preuve expirée".into()));
    }
    let message = message_preuve(contexte_serveur, contexte_demandeur, demande.horodatage);
    demande
        .demandeur
        .verifier(&message, &demande.preuve)
        .map_err(|_| Erreur::Refus("preuve d'identité invalide".into()))?;
    if demande.auteur != source.proprietaire() {
        return Err(Erreur::Refus("cet appareil ne sert pas cet auteur".into()));
    }
    let muet = match source.acces(&demande.demandeur)? {
        Acces::Refuse(raison) => return Err(Erreur::Refus(raison.into())),
        Acces::Muet => true,
        Acces::Autorise => false,
    };
    let manifeste = source.manifeste_pour(&demande.demandeur, muet)?;
    let mut posts = Vec::new();
    for id in manifeste.ids() {
        if posts.len() >= POSTS_PAR_REPONSE {
            break;
        }
        if !demande.connus.contains(&id) {
            if let Some(post) = source.post(&id)? {
                posts.push(post);
            }
        }
    }
    let parrainages = if muet { vec![] } else { source.parrainages()? };
    let (messages, position) = if muet {
        (vec![], None)
    } else {
        (
            source.messages_pour(&demande.demandeur, demande.messages_depuis)?,
            source.position_pour(&demande.demandeur)?,
        )
    };
    Ok(Reponse::Contenu {
        manifeste,
        posts,
        parrainages,
        messages,
        position,
    })
}

/// Copie de travail confiée à un relais communautaire : la « persistance temporaire »
/// offerte aux nouveaux membres. Elle expire d'elle-même.
/// Comme le relais n'a pas la clé de l'auteur, celui-ci lui confie des manifestes
/// déjà signés, un par contact.
/// Prototype : posts signés en clair ; la vraie appli les chiffrera pour que le relais ne lise rien.
#[derive(Clone, Debug)]
pub struct Hebergement {
    pub proprietaire: CleAuteur,
    pub nom: String,
    pub manifestes: BTreeMap<CleAuteur, Manifeste>,
    pub posts: Vec<Post>,
    pub parrainages: Vec<Parrainage>,
    pub expire_le: u64,
}

impl Hebergement {
    pub fn duree_depart() -> u64 {
        PERSISTANCE_DEPART_MS
    }

    pub fn actif(&self) -> bool {
        maintenant_ms() < self.expire_le
    }

    pub fn poids(&self) -> usize {
        self.posts.iter().map(|p| p.poids()).sum()
    }
}

impl Source for Hebergement {
    fn proprietaire(&self) -> CleAuteur {
        self.proprietaire
    }

    fn acces(&self, demandeur: &CleAuteur) -> Resultat<Acces> {
        if !self.actif() {
            return Ok(Acces::Refuse("hébergement expiré"));
        }
        if !self.manifestes.contains_key(demandeur) {
            return Ok(Acces::Refuse("vous n'êtes pas dans ses contacts"));
        }
        Ok(Acces::Autorise)
    }

    fn manifeste_pour(&self, demandeur: &CleAuteur, _muet: bool) -> Resultat<Manifeste> {
        // Les manifestes confiés tiennent déjà compte des restrictions de l'auteur.
        self.manifestes
            .get(demandeur)
            .cloned()
            .ok_or_else(|| Erreur::Refus("aucun manifeste".into()))
    }

    fn post(&self, id: &str) -> Resultat<Option<Post>> {
        Ok(self.posts.iter().find(|p| p.id() == id).cloned())
    }

    fn parrainages(&self) -> Resultat<Vec<Parrainage>> {
        Ok(self.parrainages.clone())
    }
}
