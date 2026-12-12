//! All the limits in one place, to keep the network light and current.
//! A personal node (`nœud perso`) on a Raspberry Pi must be able to serve thousands of posts
//! without saturating a home connection.

/// Maximum length of a post, in Unicode characters.
pub const TEXTE_MAX_CARACTERES: usize = 500;

/// Maximum size of a received file before processing (protects memory).
pub const ENTREE_MAX_OCTETS: usize = 25 * 1024 * 1024;

/// Still image: longest side after resizing, in pixels.
pub const IMAGE_MAX_COTE: u32 = 1080;
/// Still image: maximum size after recompression (JPEG).
pub const IMAGE_MAX_OCTETS: usize = 150 * 1024;
/// Starting JPEG quality, then the floor before reducing the dimensions.
pub const IMAGE_QUALITE_DEPART: u8 = 80;
pub const IMAGE_QUALITE_MIN: u8 = 45;

/// Animated GIF: longest side, number of frames, duration and maximum size.
pub const GIF_MAX_COTE: u32 = 320;
pub const GIF_MAX_IMAGES: usize = 40;
pub const GIF_MAX_DUREE_MS: u32 = 6_000;
pub const GIF_MAX_OCTETS: usize = 500 * 1024;
/// Smallest side we accept reaching when shrinking a GIF that is too heavy.
pub const GIF_COTE_MIN: u32 = 160;

/// Lifetime of a post: beyond it, it disappears everywhere, unless it is in the showcase.
pub const DUREE_VIE_MS: u64 = 7 * 24 * 3600 * 1000;
/// Absolute maximum number of posts kept in the showcase (and in the shop behind it).
/// The actual room depends on the experience score: see `score::capacite_vitrine`.
pub const VITRINE_MAX: usize = 24;
/// Posts shown in the central street; the rest is in the "shop" (`boutique`), on the person's page.
pub const VITRINE_DEVANTURE: usize = 3;
/// Maximum length of a relay chain (successive relays by real people).
pub const RELAIS_MAX: usize = 3;
/// Temporary persistence offered to new members on a community relay.
pub const PERSISTANCE_DEPART_MS: u64 = 7 * 24 * 3600 * 1000;
/// Number of levels per group (1 = closest; 2 includes 1; 3 includes 2).
pub const NIVEAUX: u8 = 3;
/// Radii offered for "around me" (`à la ronde`), in kilometres.
pub const RAYONS_KM: [u16; 4] = [2, 5, 10, 20];

/// Title of a discussion or an article, in characters.
pub const TITRE_MAX_CARACTERES: usize = 120;
/// Body of an article, in characters.
pub const ARTICLE_MAX_CARACTERES: usize = 20_000;
/// Lifetime of an article (outside the showcase).
pub const DUREE_VIE_ARTICLE_MS: u64 = 30 * 24 * 3600 * 1000;
/// Replies one person may post in one discussion.
pub const REPONSES_PAR_DISCUSSION: usize = 10;
/// Votation: question length, number and length of the options, duration bounds.
pub const VOTATION_QUESTION_MAX_CARACTERES: usize = 300;
pub const VOTATION_OPTIONS_MAX: usize = 5;
pub const VOTATION_OPTION_MAX_CARACTERES: usize = 80;
pub const VOTATION_DUREE_MIN_MS: u64 = 24 * 3600 * 1000;
pub const VOTATION_DUREE_MAX_MS: u64 = 14 * 24 * 3600 * 1000;
/// Window over which the weekly quotas of advanced publications are counted.
pub const FENETRE_QUOTA_MS: u64 = 7 * 24 * 3600 * 1000;

/// What one sync response may carry, checked by the receiver (security brief P2): a
/// malicious contact cannot saturate a phone with an oversized answer.
pub const SYNCHRO_POSTS_MAX: usize = 200;
pub const SYNCHRO_MESSAGES_MAX: usize = 500;
pub const SYNCHRO_BULLETINS_MAX: usize = 2_000;
pub const SYNCHRO_RESULTATS_MAX: usize = 50;
pub const SYNCHRO_PARRAINAGES_MAX: usize = 64;
/// Entries of one manifest (posts listed for me, showcase included).
pub const MANIFESTE_ENTREES_MAX: usize = 2_000;
/// Decoding a picture: hard limits against decompression bombs.
pub const DECODAGE_COTE_MAX: u32 = 12_000;
pub const DECODAGE_MEMOIRE_MAX: u64 = 256 * 1024 * 1024;

/// Linked computer: longest link with full rights (it can publish and write in my name),
/// and with read-only rights (security brief P2).
pub const DUREE_LIAISON_COMPLET_MAX_MS: u64 = 7 * 24 * 3600 * 1000;
pub const DUREE_LIAISON_LECTURE_MAX_MS: u64 = 30 * 24 * 3600 * 1000;

/// Private hashtags on a contact (Pro and Acquaintances only): how many, how long.
pub const ETIQUETTES_PAR_CONTACT_MAX: usize = 10;
pub const ETIQUETTE_MAX_CARACTERES: usize = 30;
/// "Recent contacts": added during this window.
pub const CONTACTS_RECENTS_MS: u64 = 30 * 24 * 3600 * 1000;

/// Sharing my exact position with family expires after this and must be confirmed again
/// (security brief P1-6: against coercive control, a share is never forgotten "on").
pub const PARTAGE_POSITION_DUREE_MS: u64 = 30 * 24 * 3600 * 1000;

/// Sponsorships that earn points, per period and per direction (given / received).
/// Further sponsorships stay valid and visible but earn nothing (security brief P0-2).
pub const PARRAINAGES_COMPTES_PAR_PERIODE: usize = 3;
/// Period over which counted sponsorships are capped.
pub const PERIODE_PARRAINAGE_MS: u64 = 30 * 24 * 3600 * 1000;

/// Proof of meeting (security brief P0-4): a personal meeting QR code (`rdv1`) is valid this
/// long, then blanked; groups need a little time.
pub const INVITATION_EPHEMERE_MS: u64 = 10 * 60 * 1000;
/// One meeting QR code may complete with this many different people, each once
/// (a table at an association meeting).
pub const RENCONTRES_PAR_INVITATION: usize = 10;
/// Largest gap accepted between the meeting time signed by the scanner and the clock of the
/// person who showed the code.
pub const ECART_HORLOGE_RENCONTRE_MS: u64 = 10 * 60 * 1000;
/// Longest validity of an online invitation (`inv2`, creates an online contact only).
pub const INVITATION_DURABLE_MAX_MS: u64 = 30 * 24 * 3600 * 1000;
/// Meetings carried by one sync response (those between the author and the requester).
pub const SYNCHRO_RENCONTRES_MAX: usize = 8;
/// Longest name accepted in an invitation, in characters.
pub const NOM_MAX_CARACTERES: usize = 80;
/// Meeting handshakes a device accepts per minute over the network (they come from strangers).
pub const RENCONTRES_RESEAU_PAR_MINUTE: usize = 30;
