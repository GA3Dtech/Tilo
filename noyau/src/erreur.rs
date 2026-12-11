use thiserror::Error;

#[derive(Debug, Error)]
pub enum Erreur {
    #[error("texte trop long : {0} caractères (maximum {max})", max = crate::limites::TEXTE_MAX_CARACTERES)]
    TexteTropLong(usize),
    #[error("post vide : il faut un texte ou un média")]
    PostVide,
    #[error("média refusé : {0}")]
    MediaRefuse(String),
    #[error("signature invalide")]
    SignatureInvalide,
    #[error("auteur inconnu : seuls les posts de vos contacts sont acceptés")]
    AuteurInconnu,
    #[error("invitation illisible : {0}")]
    InvitationIllisible(String),
    #[error("aucune identité : créez d'abord votre compte")]
    PasDIdentite,
    #[error("coordonnées invalides")]
    CoordonneesInvalides,
    #[error("ce post n'autorise pas le relais")]
    RelaisInterdit,
    #[error("chaîne de relais trop longue (maximum {max})", max = crate::limites::RELAIS_MAX)]
    ChaineTropLongue,
    #[error("vitrine pleine ({0} posts au plus pour votre score d'expérience)")]
    VitrinePleine(usize),
    #[error("opération refusée : {0}")]
    Refus(String),
    #[cfg(feature = "sqlite")]
    #[error("stockage : {0}")]
    Stockage(#[from] rusqlite::Error),
    #[error("encodage : {0}")]
    Encodage(#[from] postcard::Error),
    #[error("image : {0}")]
    Image(#[from] image::ImageError),
}

pub type Resultat<T> = Result<T, Erreur>;
