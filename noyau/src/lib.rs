//! Cœur du réseau social local et de confiance.
//!
//! Ce crate ne dépend d'aucun réseau ni d'aucun système de fichiers : il gère
//! l'identité, les posts signés, les relais, la vitrine, l'expiration, les médias
//! légers et le protocole de synchronisation. Il tourne aussi dans le navigateur
//! (WebAssembly, sans la fonctionnalité `sqlite`).
//! Le transport réel (Iroh) vit dans le crate `noeud`, la simulation dans `simulation`.

pub mod canaux;
pub mod compte;
pub mod depot;
pub mod erreur;
pub mod geohash;
pub mod horloge;
pub mod identite;
pub mod limites;
pub mod media;
pub mod messages;
pub mod pilotage;
pub mod position;
pub mod post;
pub mod reseau;
pub mod sauvegarde;
pub mod score;
#[cfg(feature = "sqlite")]
pub mod stockage;
pub mod synchro;

pub use canaux::{Canal, Vitrine};
pub use compte::{Bilan, Compte, Confiance, Lien};
pub use depot::{Contact, Depot, Liste, Statut, StockageMemoire};
pub use ed25519_dalek::Signature;
pub use erreur::{Erreur, Resultat};
pub use horloge::{maintenant_ms, regler_heure_simulee};
pub use identite::{CleAuteur, Identite, Invitation, Parrainage};
pub use media::{Media, TypeMedia};
pub use messages::{Conversation, MessageDirect};
pub use pilotage::{ClientPilote, Commande, DemandeLiaison, Droits, OrdreSigne, ReponsePilote};
pub use position::Position;
pub use post::{
    hashtags, normaliser_sujet, Audience, Brouillon, Cercle, ContenuPost, EntreeManifeste, Groupe, Manifeste, Post,
    PublicationSujet,
};
pub use reseau::{LienReseau, NoeudReseau, Reseau};
pub use sauvegarde::Resume as ResumeSauvegarde;
pub use score::{Action, Sanction, Score};
#[cfg(feature = "sqlite")]
pub use stockage::StockageSqlite;
pub use synchro::{Demande, Hebergement, Reponse};
