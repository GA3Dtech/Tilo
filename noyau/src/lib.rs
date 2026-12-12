//! Core of the local, trusted social network.
//!
//! This crate depends on neither a network nor a filesystem: it handles
//! identity, signed posts, relays, the showcase (`vitrine`), expiration, lightweight
//! media and the synchronisation protocol. It also runs in the browser
//! (WebAssembly, without the `sqlite` feature).
//! The real transport (Iroh) lives in the `noeud` crate, the simulation in `simulation`.

pub mod appareils;
pub mod boite;
pub mod attestations;
pub mod canaux;
pub mod carte;
pub mod compte;
mod controle;
pub mod courrier;
pub mod depot;
pub mod erreur;
pub mod etiquettes;
pub mod geohash;
pub mod greffe;
pub mod horloge;
pub mod institution;
pub mod identite;
pub mod jury;
pub mod langue;
pub mod limites;
pub mod media;
pub mod messages;
pub mod mots;
pub mod passage;
pub mod pilotage;
pub mod points;
pub mod points_compte;
pub mod position;
pub mod post;
pub mod publications;
pub mod rencontre;
pub mod reseau;
pub mod retour;
pub mod sauvegarde;
pub mod score;
pub mod seance;
#[cfg(feature = "sqlite")]
pub mod stockage;
pub mod synchro;

pub use appareils::{AppareilsSignes, Collecte, Instantane};
pub use boite::{AnnonceBoite, Boite, DemandeBoite, Releve, ReponseBoite};
pub use attestations::Attestations;
pub use canaux::{Canal, Vitrine};
pub use carte::{CarteSignataire, LienSignataire};
pub use compte::{Bilan, Compte, Confiance, Lien};
pub use depot::{Contact, Depot, Liste, Statut, StockageMemoire};
pub use ed25519_dalek::Signature;
pub use erreur::{Erreur, Resultat};
pub use greffe::{DossierAJuger, IssueSignalement, SuiviSignalement};
pub use horloge::{maintenant_ms, regler_heure_simulee};
pub use identite::{CleAuteur, Identite, Invitation, Parrainage};
pub use jury::{Choix, Decision, Motif};
pub use langue::Langue;
pub use media::{Media, TypeMedia};
pub use messages::{Conversation, MessageDirect};
pub use passage::{ContactPassage, MessagePassage, Recu, VotesPoint};
pub use pilotage::{ClientPilote, Commande, DemandeLiaison, Droits, OrdreSigne, ReponsePilote};
pub use points::{
    BrouillonPoint, FormatQr, GenreLieu, GenrePoint, IdPoint, MotifRetrait, Point, PointPartage, QuoiRecherche,
    RetraitPoint, TypePoint,
};
pub use points_compte::{DroitPoint, EtatPoint, PointConnu};
pub use position::Position;
pub use post::{
    hashtags, normaliser_sujet, Audience, Brouillon, Cercle, ContenuPost, EntreeManifeste, Genre, GenreAvance, Groupe,
    Manifeste, Post, PublicationSujet,
};
pub use publications::{Bulletin, DroitAvance, Resultats};
pub use rencontre::{DemiRencontre, InvitationDurable, InvitationEphemere, Rencontre};
pub use reseau::{LienReseau, NoeudReseau, Reseau};
pub use retour::{Enveloppe, GenreRetour, Retour};
pub use sauvegarde::Resume as ResumeSauvegarde;
pub use score::{Action, Palier, Sanction, Score, ScoreObserve};
#[cfg(feature = "sqlite")]
pub use stockage::StockageSqlite;
pub use synchro::{Demande, Hebergement, Reponse};
