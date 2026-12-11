//! Toutes les limites au même endroit, pour garder le réseau léger et actuel.
//! Un nœud perso sur Raspberry Pi doit pouvoir servir des milliers de posts
//! sans saturer une connexion domestique.

/// Longueur maximale d'un post, en caractères Unicode.
pub const TEXTE_MAX_CARACTERES: usize = 500;

/// Taille maximale d'un fichier reçu avant traitement (protège la mémoire).
pub const ENTREE_MAX_OCTETS: usize = 25 * 1024 * 1024;

/// Image fixe : plus grand côté après redimensionnement, en pixels.
pub const IMAGE_MAX_COTE: u32 = 1080;
/// Image fixe : poids maximal après recompression (JPEG).
pub const IMAGE_MAX_OCTETS: usize = 150 * 1024;
/// Qualité JPEG de départ, puis plancher avant de réduire la taille.
pub const IMAGE_QUALITE_DEPART: u8 = 80;
pub const IMAGE_QUALITE_MIN: u8 = 45;

/// GIF animé : plus grand côté, nombre d'images, durée et poids maximum.
pub const GIF_MAX_COTE: u32 = 320;
pub const GIF_MAX_IMAGES: usize = 40;
pub const GIF_MAX_DUREE_MS: u32 = 6_000;
pub const GIF_MAX_OCTETS: usize = 500 * 1024;
/// Plus petit côté qu'on accepte d'atteindre en réduisant un GIF trop lourd.
pub const GIF_COTE_MIN: u32 = 160;

/// Durée de vie d'un post : au-delà, il disparaît partout, sauf s'il est en vitrine.
pub const DUREE_VIE_MS: u64 = 7 * 24 * 3600 * 1000;
/// Nombre maximal absolu de posts gardés en vitrine (et dans la boutique derrière).
/// La place réelle dépend du score d'expérience : voir `score::capacite_vitrine`.
pub const VITRINE_MAX: usize = 24;
/// Posts montrés dans la rue centrale ; le reste est dans la « boutique », sur la page de la personne.
pub const VITRINE_DEVANTURE: usize = 3;
/// Longueur maximale d'une chaîne de relais (relais successifs par de vraies personnes).
pub const RELAIS_MAX: usize = 3;
/// Persistance temporaire offerte aux nouveaux membres sur un relais communautaire.
pub const PERSISTANCE_DEPART_MS: u64 = 7 * 24 * 3600 * 1000;
/// Nombre de niveaux par groupe (1 = proches ; 2 inclut 1 ; 3 inclut 2).
pub const NIVEAUX: u8 = 3;
/// Rayons proposés pour « à la ronde », en kilomètres.
pub const RAYONS_KM: [u16; 4] = [2, 5, 10, 20];
