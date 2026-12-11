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
