//! Tilo points: small, signed, public objects attached to a place or a thing
//! (a listing on a bike, a shop window, a lost-cat poster, a question under the linden,
//! a book box). Design: `docs/design/points-tilo.md`.
//!
//! A point is printed as a QR code holding an https URL whose **fragment** carries the whole
//! signed point (`…/p#pt1.<base64url(deflate(postcard(PointPartage)))>`): the web server never
//! sees it, and scanning an inline point contacts nobody.
//!
//! What a point never holds: a personal network address (Iroh ticket, IP literal, compact
//! address `a1.…`) or a personal invitation (`inv1…`, `inv2…`). `Point::verifier` refuses them,
//! in the mailbox hints, the mirror URL and the text alike (security brief P1-4).
//!
//! This module holds the data model, verification and encoding; what an account does with
//! points (create, quotas, follow, revisions) is in `points_compte.rs`, the signer card in
//! `carte.rs`, institution keys in `institution.rs`.

use std::fmt;

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::identite::contexte;
use crate::limites::*;
use crate::{geohash, maintenant_ms, CleAuteur, Erreur, Identite, Langue, Parrainage, Resultat};

/// Format version of `ContenuPoint`.
pub const VERSION_POINT: u8 = 1;
/// Prefix of an inline point code. It never overlaps `inv1`/`inv2` (personal invitation),
/// `par1` (sponsorship) or `tilo-noeud1.` (node pairing).
pub const PREFIXE_POINT: &str = "pt1.";
/// Default web viewer (static page, reads the fragment in the browser). The app accepts a
/// `#pt1.` payload whatever the host, so the QR keeps working if the viewer moves.
pub const VISIONNEUSE: &str = "https://ga3dtech.github.io/Tilo/p/";

const JOUR_MS: u64 = 24 * 3600 * 1000;

/// Identifier of a point: `blake3(postcard(author, number))[..16]`, stable across revisions.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct IdPoint(pub [u8; 16]);

impl IdPoint {
    pub fn calculer(auteur: &CleAuteur, numero: u64) -> Self {
        let octets = postcard::to_stdvec(&(auteur, numero)).unwrap_or_default();
        let mut id = [0u8; 16];
        id.copy_from_slice(&blake3::hash(&octets).as_bytes()[..16]);
        IdPoint(id)
    }

    pub fn hex(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.0)
    }

    pub fn depuis_hex(texte: &str) -> Option<Self> {
        let octets = data_encoding::HEXLOWER.decode(texte.trim().as_bytes()).ok()?;
        Some(IdPoint(octets.try_into().ok()?))
    }
}

impl fmt::Debug for IdPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IdPoint({})", &self.hex()[..8])
    }
}

impl fmt::Display for IdPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

/// What was lost or found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QuoiRecherche {
    Animal,
    Objet,
}

/// Kind of place channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GenreLieu {
    /// Building hall (usually closed: members only).
    Immeuble,
    /// Trail, lake.
    Sentier,
    /// Mountain hut.
    Cabane,
    BoiteALivres,
    /// Public pillar of a commune (water cuts, snow clearing, opening hours).
    Pilier,
    /// Fete, concert, match: lives at most `DUREE_VIE_EVENEMENT_MS`.
    Evenement,
    Club,
    Autre,
}

impl GenreLieu {
    pub const TOUS: [GenreLieu; 8] = [
        GenreLieu::Immeuble,
        GenreLieu::Sentier,
        GenreLieu::Cabane,
        GenreLieu::BoiteALivres,
        GenreLieu::Pilier,
        GenreLieu::Evenement,
        GenreLieu::Club,
        GenreLieu::Autre,
    ];
}

/// Kind of point, with its own data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GenrePoint {
    /// Object for sale / to give / to lend (library of things). 7 days, renewable twice.
    Annonce {
        prix_centimes: Option<u32>,
        don: bool,
        pret: bool,
    },
    /// Lost (`perdu`) or found animal or object. 14 days, renewable once; a withdrawal
    /// "found" ends it at once.
    Recherche { quoi: QuoiRecherche, perdu: bool },
    /// A shop window: a channel of short updates (opening hours, arrivals, unsold goods).
    Vitrine { horaires: Option<String> },
    /// A place channel. `ferme` = members only (closed places come with phase 2).
    Lieu { lieu: GenreLieu, ferme: bool },
    /// A consultative question on a place (poster, stall). Always shown as consultative.
    Question { options: Vec<String>, cloture: u64 },
    /// An article flyer: summary inline, body fetched by reference (30 days).
    Article {
        empreinte_corps: [u8; 32],
        taille_corps: u32,
    },
}

/// The kinds without their data: for quotas, tier gates and translations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TypePoint {
    Annonce,
    Recherche,
    Vitrine,
    Lieu,
    Question,
    Article,
}

impl TypePoint {
    pub const TOUS: [TypePoint; 6] = [
        TypePoint::Annonce,
        TypePoint::Recherche,
        TypePoint::Vitrine,
        TypePoint::Lieu,
        TypePoint::Question,
        TypePoint::Article,
    ];

    /// Is this a lasting place (shop, hall, trail…), whose sticker the scanner remembers?
    pub fn est_un_lieu(self) -> bool {
        matches!(self, TypePoint::Vitrine | TypePoint::Lieu)
    }
}

impl GenrePoint {
    pub fn type_point(&self) -> TypePoint {
        match self {
            GenrePoint::Annonce { .. } => TypePoint::Annonce,
            GenrePoint::Recherche { .. } => TypePoint::Recherche,
            GenrePoint::Vitrine { .. } => TypePoint::Vitrine,
            GenrePoint::Lieu { .. } => TypePoint::Lieu,
            GenrePoint::Question { .. } => TypePoint::Question,
            GenrePoint::Article { .. } => TypePoint::Article,
        }
    }

    /// Longest lifetime of one revision, and how many renewals are allowed.
    pub fn duree_max(&self) -> (u64, u64) {
        match self {
            GenrePoint::Annonce { .. } => (DUREE_VIE_ANNONCE_MS, ANNONCE_RENOUVELLEMENTS),
            GenrePoint::Recherche { .. } => (DUREE_VIE_RECHERCHE_MS, RECHERCHE_RENOUVELLEMENTS),
            GenrePoint::Lieu {
                lieu: GenreLieu::Evenement,
                ..
            } => (DUREE_VIE_EVENEMENT_MS, 0),
            GenrePoint::Vitrine { .. } | GenrePoint::Lieu { .. } => (DUREE_VIE_LIEU_MS, LIEU_RENOUVELLEMENTS),
            GenrePoint::Question { .. } => (VOTATION_DUREE_MAX_MS + QUESTION_RESULTAT_GARDE_MS, 0),
            GenrePoint::Article { .. } => (DUREE_VIE_ARTICLE_MS, 0),
        }
    }
}

/// A photo by reference only (never inline in a QR).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefMedia {
    pub empreinte: [u8; 32],
    pub octets: u32,
    pub largeur: u16,
    pub hauteur: u16,
}

/// The signed part of a point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuPoint {
    /// Format version, `VERSION_POINT`.
    pub version: u8,
    pub auteur: CleAuteur,
    /// Author-local counter: the id is `hash(auteur, numero)`.
    pub numero: u64,
    /// 0, 1, 2…: a new revision replaces the previous one everywhere it is known.
    pub revision: u32,
    /// Signing time of revision 0 (bounds renewals).
    pub cree_le: u64,
    /// Signing time of this revision (ms).
    pub horodatage: u64,
    /// Hard expiry, bounded per kind.
    pub expire_le: u64,
    pub nom_auteur: String,
    /// 5 km geohash of the PLACE (not of the author's home).
    pub zone: String,
    pub langue: Langue,
    pub titre: String,
    pub texte: String,
    pub genre: GenrePoint,
    pub media: Option<RefMedia>,
    /// Claimed institution domain, checked through its `.well-known/tilo.json`.
    pub domaine: Option<String>,
    /// At most two mailbox hints: community relays only, never a personal address.
    pub boites: Vec<String>,
    /// https URL of a static signed copy (only with a domain).
    pub miroir: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub contenu: ContenuPoint,
    pub signature: Signature,
}

/// What an author gives to create (or revise) a point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrouillonPoint {
    pub titre: String,
    pub texte: String,
    pub genre: GenrePoint,
    /// Zone of the place; `None` = the author's zone.
    pub zone: Option<String>,
    pub langue: Option<Langue>,
    /// Lifetime of this revision; `None` = the longest allowed for the kind.
    pub duree_ms: Option<u64>,
    pub media: Option<RefMedia>,
    pub domaine: Option<String>,
    pub boites: Vec<String>,
    pub miroir: Option<String>,
}

impl BrouillonPoint {
    pub fn nouveau(titre: &str, texte: &str, genre: GenrePoint) -> Self {
        BrouillonPoint {
            titre: titre.trim().to_string(),
            texte: texte.trim().to_string(),
            genre,
            zone: None,
            langue: None,
            duree_ms: None,
            media: None,
            domaine: None,
            boites: vec![],
            miroir: None,
        }
    }
}

fn refus(texte: &str) -> Erreur {
    Erreur::Refus(texte.to_string())
}

/// Prefixes of codes that identify a person or a device: never inside a public point.
const PREFIXES_PERSONNELS: [&str; 5] = ["inv1", "inv2", "tilo-noeud1.", "a1.", "par1"];

/// Does this text carry what looks like a personal invitation or network address?
/// (Invitation codes, node pairing codes, compact addresses, long opaque codes such as an
/// Iroh node id or ticket, IP literals.)
pub fn contient_adresse_personnelle(texte: &str) -> bool {
    texte
        .split(|c: char| c.is_whitespace() || c == '#' || c == '/' || c == '?' || c == '=')
        .any(|mot| {
            let mot = mot.trim_matches(|c: char| !c.is_alphanumeric());
            let minuscule = mot.to_ascii_lowercase();
            let opaque = mot.len() >= 40 && mot.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            let code = PREFIXES_PERSONNELS
                .iter()
                .any(|p| minuscule.starts_with(p) && mot.len() >= p.len() + 16);
            opaque || code || est_ip(mot)
        })
}

/// An IPv4 or IPv6 literal (with or without port / brackets).
fn est_ip(mot: &str) -> bool {
    let nu = mot.trim_start_matches('[').split(']').next().unwrap_or("");
    if nu.parse::<std::net::Ipv6Addr>().is_ok() {
        return true;
    }
    let hote = nu.rsplit_once(':').map(|(h, _)| h).unwrap_or(nu);
    hote.parse::<std::net::Ipv4Addr>().is_ok()
}

/// A DNS name such as `commune-x.ch` (lowercase, at least one dot, no IP literal).
pub fn domaine_valide(domaine: &str) -> bool {
    let d = domaine;
    !d.is_empty()
        && d.len() <= POINT_ADRESSE_MAX_CARACTERES
        && d.contains('.')
        && !est_ip(d)
        && d != "localhost"
        && !d.ends_with(".local")
        && d.split('.').all(|etiquette| {
            !etiquette.is_empty()
                && etiquette.len() <= 63
                && !etiquette.starts_with('-')
                && !etiquette.ends_with('-')
                && etiquette
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// A public https URL on a DNS name: no IP literal, no port, no credentials, no fragment,
/// and nothing that looks like a personal code.
pub fn url_publique_valide(url: &str) -> bool {
    let Some(reste) = url.strip_prefix("https://") else {
        return false;
    };
    if url.len() > POINT_ADRESSE_MAX_CARACTERES
        || url.contains('#')
        || url.contains('@')
        || url.contains(char::is_whitespace)
    {
        return false;
    }
    let hote = reste.split('/').next().unwrap_or("");
    domaine_valide(hote) && !contient_adresse_personnelle(reste)
}

fn longueur(texte: &str) -> usize {
    texte.chars().count()
}

impl ContenuPoint {
    /// Checks everything but the signature.
    pub fn valider(&self) -> Resultat<()> {
        if self.version != VERSION_POINT {
            return Err(refus("version de point inconnue"));
        }
        let nom = self.nom_auteur.trim();
        if nom.is_empty() || longueur(nom) > POINT_NOM_MAX_CARACTERES {
            return Err(refus("nom d'auteur vide ou trop long"));
        }
        if self.titre.trim().is_empty() || longueur(&self.titre) > POINT_TITRE_MAX_CARACTERES {
            return Err(refus("titre vide ou trop long"));
        }
        if longueur(&self.texte) > POINT_TEXTE_MAX_CARACTERES {
            return Err(Erreur::TexteTropLong(longueur(&self.texte)));
        }
        if !geohash::zone_valide(&self.zone) {
            return Err(refus("zone invalide"));
        }
        for texte in [&self.titre, &self.texte, &self.nom_auteur] {
            if contient_adresse_personnelle(texte) {
                return Err(refus(
                    "un point public ne contient jamais d'invitation ni d'adresse personnelle",
                ));
            }
        }
        // Lifetime.
        let (duree, renouvellements) = self.genre.duree_max();
        if self.cree_le > self.horodatage || (self.revision == 0 && self.cree_le != self.horodatage) {
            return Err(refus("dates du point incohérentes"));
        }
        if self.expire_le <= self.horodatage
            || self.expire_le - self.horodatage > duree
            || self.expire_le - self.cree_le > duree.saturating_mul(1 + renouvellements)
        {
            return Err(refus("durée de vie hors limites pour ce genre de point"));
        }
        match &self.genre {
            GenrePoint::Vitrine { horaires: Some(h) } if longueur(h) > POINT_HORAIRES_MAX_CARACTERES => {
                return Err(refus("horaires trop longs"));
            }
            GenrePoint::Question { options, cloture } => {
                if options.len() < POINT_OPTIONS_MIN || options.len() > VOTATION_OPTIONS_MAX {
                    return Err(refus("une question a de 2 à 5 options"));
                }
                if options.iter().any(|o| {
                    o.trim().is_empty()
                        || longueur(o) > VOTATION_OPTION_MAX_CARACTERES
                        || contient_adresse_personnelle(o)
                }) {
                    return Err(refus("option vide ou trop longue"));
                }
                let ouverte = cloture.saturating_sub(self.cree_le);
                if *cloture <= self.cree_le || !(VOTATION_DUREE_MIN_MS..=VOTATION_DUREE_MAX_MS).contains(&ouverte) {
                    return Err(refus("clôture entre 1 et 14 jours"));
                }
                if self.expire_le > cloture + QUESTION_RESULTAT_GARDE_MS {
                    return Err(refus("le résultat est gardé 30 jours après la clôture"));
                }
            }
            GenrePoint::Article { taille_corps, .. } if *taille_corps as usize > ARTICLE_MAX_CARACTERES * 4 => {
                return Err(refus("corps d'article trop long"));
            }
            _ => {}
        }
        if let Some(m) = &self.media {
            if m.octets as usize > IMAGE_MAX_OCTETS
                || m.largeur as u32 > IMAGE_MAX_COTE
                || m.hauteur as u32 > IMAGE_MAX_COTE
            {
                return Err(refus("photo trop lourde"));
            }
        }
        // Addresses: community relays and institution websites only (P1-4).
        if self.boites.len() > POINT_BOITES_MAX || self.boites.iter().any(|b| !url_publique_valide(b)) {
            return Err(refus(
                "boîte aux lettres invalide : relais communautaire en https seulement",
            ));
        }
        if let Some(d) = &self.domaine {
            if !domaine_valide(d) {
                return Err(refus("domaine invalide"));
            }
        }
        if let Some(m) = &self.miroir {
            let Some(d) = &self.domaine else {
                return Err(refus("un miroir exige un domaine vérifiable"));
            };
            let hote = m.trim_start_matches("https://").split('/').next().unwrap_or("");
            if !url_publique_valide(m) || (hote != d && !hote.ends_with(&format!(".{d}"))) {
                return Err(refus("le miroir doit être sur le domaine du point"));
            }
        }
        Ok(())
    }
}

impl Point {
    /// Builds and signs revision `revision` of point `numero`.
    pub fn signer(
        identite: &Identite,
        numero: u64,
        revision: u32,
        cree_le: Option<u64>,
        brouillon: BrouillonPoint,
    ) -> Resultat<Point> {
        let maintenant = maintenant_ms();
        let (duree_max, _) = brouillon.genre.duree_max();
        let cree_le = if revision == 0 {
            maintenant
        } else {
            cree_le.unwrap_or(maintenant)
        };
        let expire_le = match &brouillon.genre {
            GenrePoint::Question { cloture, .. } => {
                maintenant
                    + brouillon
                        .duree_ms
                        .unwrap_or(u64::MAX)
                        .min(cloture.saturating_sub(maintenant) + QUESTION_RESULTAT_GARDE_MS)
            }
            _ => maintenant + brouillon.duree_ms.unwrap_or(duree_max).min(duree_max),
        };
        let contenu = ContenuPoint {
            version: VERSION_POINT,
            auteur: identite.cle_publique(),
            numero,
            revision,
            cree_le,
            horodatage: maintenant,
            expire_le,
            nom_auteur: identite.nom.clone(),
            zone: brouillon.zone.unwrap_or_else(|| identite.zone.clone()),
            langue: brouillon.langue.unwrap_or_default(),
            titre: brouillon.titre.trim().to_string(),
            texte: brouillon.texte.trim().to_string(),
            genre: brouillon.genre,
            media: brouillon.media,
            domaine: brouillon.domaine.map(|d| d.trim().to_ascii_lowercase()),
            boites: brouillon.boites,
            miroir: brouillon.miroir,
        };
        contenu.valider()?;
        let signature = identite.signer_avec_contexte(contexte::POINT, &contenu)?;
        Ok(Point { contenu, signature })
    }

    /// Signature, format and limits (no network). Expiry is checked apart (`expire`).
    pub fn verifier(&self) -> Resultat<()> {
        self.contenu.valider()?;
        self.contenu
            .auteur
            .verifier_avec_contexte(contexte::POINT, &self.contenu, &self.signature)
    }

    pub fn id(&self) -> IdPoint {
        IdPoint::calculer(&self.contenu.auteur, self.contenu.numero)
    }

    pub fn type_point(&self) -> TypePoint {
        self.contenu.genre.type_point()
    }

    pub fn expire(&self, maintenant: u64) -> bool {
        self.contenu.expire_le <= maintenant
    }

    /// For a question: is it closed?
    pub fn cloturee(&self, maintenant: u64) -> bool {
        matches!(self.contenu.genre, GenrePoint::Question { cloture, .. } if cloture <= maintenant)
    }
}

/// Why a point ends early.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MotifRetrait {
    Vendu,
    Trouve,
    Retire,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuRetrait {
    pub point: IdPoint,
    pub auteur: CleAuteur,
    pub horodatage: u64,
    pub motif: MotifRetrait,
}

/// Withdrawal of a point, signed by its author: it ends the point everywhere it is known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetraitPoint {
    pub contenu: ContenuRetrait,
    pub signature: Signature,
}

impl RetraitPoint {
    pub fn signer(identite: &Identite, point: IdPoint, motif: MotifRetrait) -> Resultat<Self> {
        let contenu = ContenuRetrait {
            point,
            auteur: identite.cle_publique(),
            horodatage: maintenant_ms(),
            motif,
        };
        let signature = identite.signer_avec_contexte(contexte::POINT_RETRAIT, &contenu)?;
        Ok(RetraitPoint { contenu, signature })
    }

    pub fn verifier(&self) -> Resultat<()> {
        self.contenu
            .auteur
            .verifier_avec_contexte(contexte::POINT_RETRAIT, &self.contenu, &self.signature)
    }
}

/// What a QR code holds: the point plus at most two sponsorships of its author, so a scanner
/// who knows a sponsor sees "sponsored by Marie" without any network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointPartage {
    pub point: Point,
    pub parrainages: Vec<Parrainage>,
}

/// Print formats, with the room each leaves for the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormatQr {
    /// Sticker on an object (≥ 5 cm).
    Autocollant,
    /// A6 card, table tent.
    A6,
    /// A5 / A4 poster.
    Affiche,
    /// A screen (re-rendered, so it can be denser than a sticker).
    Ecran,
}

impl FormatQr {
    pub const TOUS: [FormatQr; 4] = [FormatQr::Autocollant, FormatQr::A6, FormatQr::Affiche, FormatQr::Ecran];

    /// Characters of `pt1.…` code that still scan reliably at this size.
    pub fn budget(self) -> usize {
        match self {
            FormatQr::Autocollant => QR_AUTOCOLLANT_MAX,
            FormatQr::A6 => QR_A6_MAX,
            FormatQr::Affiche => QR_AFFICHE_MAX,
            FormatQr::Ecran => QR_ECRAN_MAX,
        }
    }
}

impl PointPartage {
    pub fn nouveau(point: Point, parrainages: &[Parrainage]) -> Self {
        let auteur = point.contenu.auteur;
        PointPartage {
            point,
            parrainages: parrainages
                .iter()
                .filter(|p| p.contenu.filleul == auteur)
                .take(POINT_PARRAINAGES_MAX)
                .cloned()
                .collect(),
        }
    }

    /// `pt1.<base64url(deflate(postcard))>`.
    pub fn encoder(&self) -> Resultat<String> {
        let octets = postcard::to_stdvec(self)?;
        let compresse = miniz_oxide::deflate::compress_to_vec(&octets, 10);
        Ok(format!(
            "{PREFIXE_POINT}{}",
            data_encoding::BASE64URL_NOPAD.encode(&compresse)
        ))
    }

    /// The full URL to print: the viewer, then the code in the fragment.
    pub fn url(&self, visionneuse: &str) -> Resultat<String> {
        Ok(format!("{}#{}", visionneuse.trim_end_matches('#'), self.encoder()?))
    }

    /// Reads a scanned code (a bare `pt1.…` or any URL with `#pt1.…`, whatever the host),
    /// checks the point's signature and limits, and keeps only the authentic sponsorships of
    /// its author. An expired point is still returned (the interfaces say "expired on …").
    pub fn decoder(texte: &str) -> Resultat<Self> {
        let code = extraire_code(texte).ok_or_else(|| refus("ce n'est pas un point Tilo"))?;
        let corps = &code[PREFIXE_POINT.len()..];
        if corps.len() > POINT_DECODE_MAX_OCTETS {
            return Err(refus("code de point trop long"));
        }
        let compresse = data_encoding::BASE64URL_NOPAD
            .decode(corps.as_bytes())
            .map_err(|_| refus("code de point illisible"))?;
        let octets = miniz_oxide::inflate::decompress_to_vec_with_limit(&compresse, POINT_DECODE_MAX_OCTETS)
            .map_err(|_| refus("code de point illisible"))?;
        let mut partage: PointPartage = postcard::from_bytes(&octets)?;
        partage.point.verifier()?;
        let auteur = partage.point.contenu.auteur;
        partage
            .parrainages
            .retain(|p| p.contenu.filleul == auteur && p.verifier().is_ok());
        partage.parrainages.truncate(POINT_PARRAINAGES_MAX);
        Ok(partage)
    }
}

/// Finds the `pt1.…` code in a scanned text: either the text itself, or the fragment of a URL.
pub fn extraire_code(texte: &str) -> Option<&str> {
    let texte = texte.trim();
    let code = if texte.starts_with(PREFIXE_POINT) {
        texte
    } else {
        let (_, fragment) = texte.split_once('#')?;
        fragment
    };
    code.starts_with(PREFIXE_POINT).then_some(code)
}

/// Is this scanned text a Tilo point?
pub fn est_un_point(texte: &str) -> bool {
    extraire_code(texte).is_some()
}

/// The richest code that fits the print format: with two, one or no sponsorship.
/// Returns the code and the number of sponsorships left out.
pub fn encoder_pour(point: &Point, parrainages: &[Parrainage], format: FormatQr) -> Resultat<(String, usize)> {
    let disponibles = PointPartage::nouveau(point.clone(), parrainages).parrainages;
    for garder in (0..=disponibles.len()).rev() {
        let code = PointPartage {
            point: point.clone(),
            parrainages: disponibles[..garder].to_vec(),
        }
        .encoder()?;
        if code.len() <= format.budget() {
            return Ok((code, disponibles.len() - garder));
        }
    }
    Err(refus(
        "trop long pour ce format : raccourcissez le texte ou choisissez une affiche",
    ))
}

/// Days left before a point expires (rounded up), for display.
pub fn jours_restants(point: &Point, maintenant: u64) -> u64 {
    point.contenu.expire_le.saturating_sub(maintenant).div_ceil(JOUR_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horloge::regler_heure_simulee;

    fn alice() -> Identite {
        Identite::generer("Alice Martin", 46.52, 6.63).unwrap()
    }

    fn velo() -> BrouillonPoint {
        BrouillonPoint::nouveau(
            "Vélo de ville, 3 vitesses",
            "Bon état, pneus neufs. À voir devant le 12, rue du Bourg. Le soir après 18 h.",
            GenrePoint::Annonce {
                prix_centimes: Some(8_000),
                don: false,
                pret: false,
            },
        )
    }

    #[test]
    fn signe_verifie_et_id_stable() {
        let a = alice();
        let p = Point::signer(&a, 1, 0, None, velo()).unwrap();
        assert!(p.verifier().is_ok());
        assert_eq!(p.id(), IdPoint::calculer(&a.cle_publique(), 1));
        let r = Point::signer(&a, 1, 1, Some(p.contenu.cree_le), velo()).unwrap();
        assert_eq!(r.id(), p.id());
        assert_ne!(Point::signer(&a, 2, 0, None, velo()).unwrap().id(), p.id());
        let mut faux = p.clone();
        faux.contenu.titre = "Vélo de course".into();
        assert!(faux.verifier().is_err());
    }

    #[test]
    fn signature_de_point_pas_valable_ailleurs() {
        // A post signature cannot be replayed as a point and the other way round (P0-3).
        let a = alice();
        let p = Point::signer(&a, 1, 0, None, velo()).unwrap();
        assert!(a
            .cle_publique()
            .verifier_avec_contexte(contexte::POST, &p.contenu, &p.signature)
            .is_err());
        let r = RetraitPoint::signer(&a, p.id(), MotifRetrait::Vendu).unwrap();
        assert!(r.verifier().is_ok());
        assert!(a
            .cle_publique()
            .verifier_avec_contexte(contexte::POINT, &r.contenu, &r.signature)
            .is_err());
    }

    #[test]
    fn bornes_par_genre() {
        let a = alice();
        let mut b = velo();
        b.duree_ms = Some(30 * JOUR_MS);
        let p = Point::signer(&a, 1, 0, None, b).unwrap();
        // Asking for more than allowed is clamped to the kind's bound.
        assert_eq!(p.contenu.expire_le - p.contenu.horodatage, DUREE_VIE_ANNONCE_MS);
        // A forged longer life does not verify, even re-signed.
        let mut c = p.contenu.clone();
        c.expire_le += JOUR_MS;
        assert!(c.valider().is_err());
        // Renewals: at most two, i.e. 21 days since the first revision.
        regler_heure_simulee(Some(p.contenu.cree_le + 20 * JOUR_MS));
        let renouvele = Point::signer(&a, 1, 2, Some(p.contenu.cree_le), velo());
        regler_heure_simulee(None);
        assert!(renouvele.is_err(), "beyond 3 × 7 days since creation");
        // Text sizes.
        let mut long = velo();
        long.texte = "x".repeat(POINT_TEXTE_MAX_CARACTERES + 1);
        assert!(Point::signer(&a, 3, 0, None, long).is_err());
        // Questions: 2 to 5 options, closing within 1 to 14 days.
        let q = |options: Vec<&str>, jours: u64| {
            Point::signer(
                &a,
                4,
                0,
                None,
                BrouillonPoint::nouveau(
                    "Un banc ici ?",
                    "",
                    GenrePoint::Question {
                        options: options.into_iter().map(String::from).collect(),
                        cloture: maintenant_ms() + jours * JOUR_MS,
                    },
                ),
            )
        };
        assert!(q(vec!["Oui", "Non"], 7).is_ok());
        assert!(q(vec!["Oui"], 7).is_err());
        assert!(q(vec!["Oui", "Non"], 30).is_err());
    }

    #[test]
    fn jamais_d_adresse_personnelle_ni_d_invitation() {
        let a = alice();
        let invitation = a.invitation(Some("ticket".into()), vec![]).encoder().unwrap();
        let mut b = velo();
        b.texte = format!("Ajoutez-moi : {invitation}");
        assert!(Point::signer(&a, 1, 0, None, b).is_err());
        for boite in [
            "http://relais.example.ch",
            "https://192.168.1.10/boite",
            "https://[2001:db8::1]/",
            "https://relais.example.ch:8443/",
            "a1.AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "https://relais.example.ch/#inv1AAAAAAAAAAAAAAAAAAAAAAA",
            "https://relais.example.ch/inv1AAAAAAAAAAAAAAAAAAAAAAAAAA",
            "https://localhost/",
        ] {
            let mut b = velo();
            b.boites = vec![boite.into()];
            assert!(Point::signer(&a, 1, 0, None, b).is_err(), "{boite}");
        }
        let mut b = velo();
        b.boites = vec!["https://relais.tilo-gemeinde.ch/boite".into()];
        assert!(Point::signer(&a, 1, 0, None, b).is_ok());
        // A mirror needs a domain, and must live on it.
        let mut b = velo();
        b.miroir = Some("https://commune-x.ch/tilo/p1".into());
        assert!(Point::signer(&a, 1, 0, None, b.clone()).is_err());
        b.domaine = Some("commune-x.ch".into());
        assert!(Point::signer(&a, 1, 0, None, b.clone()).is_ok());
        b.domaine = Some("autre.ch".into());
        assert!(Point::signer(&a, 1, 0, None, b).is_err());
    }

    #[test]
    fn code_pt1_aller_retour_et_falsification() {
        let a = alice();
        let bob = Identite::generer("Bob", 46.51, 6.62).unwrap();
        let parrainage = bob.parrainer(&a.invitation(None, vec![]), &crate::rencontre::rencontre_entre(&bob, &a)).unwrap();
        let p = Point::signer(&a, 1, 0, None, velo()).unwrap();
        let partage = PointPartage::nouveau(p.clone(), &[parrainage.clone()]);
        let url = partage.url(VISIONNEUSE).unwrap();
        assert!(url.starts_with("https://") && url.contains("#pt1."));
        // Any host works: only the fragment counts.
        let ailleurs = url.replace("ga3dtech.github.io/Tilo/p/", "miroir.example.org/x");
        for texte in [url.as_str(), ailleurs.as_str(), partage.encoder().unwrap().as_str()] {
            let lu = PointPartage::decoder(texte).unwrap();
            assert_eq!(lu, partage);
        }
        assert!(!est_un_point("inv1AAAA"));
        assert!(PointPartage::decoder("https://example.org/p#inv1AAAA").is_err());
        // Tampering: a changed title no longer verifies.
        let mut faux = partage.clone();
        faux.point.contenu.titre = "Vélo volé".into();
        assert!(PointPartage::decoder(&faux.encoder().unwrap()).is_err());
        // A sponsorship of somebody else is dropped, not trusted.
        let carole = Identite::generer("Carole", 46.5, 6.6).unwrap();
        let autre = bob.parrainer(&carole.invitation(None, vec![]), &crate::rencontre::rencontre_entre(&bob, &carole)).unwrap();
        let melange = PointPartage {
            point: p,
            parrainages: vec![autre, parrainage],
        };
        let lu = PointPartage::decoder(&melange.encoder().unwrap()).unwrap();
        assert_eq!(lu.parrainages.len(), 1);
        // Random bytes never panic.
        for n in 0..200u32 {
            let bruit: Vec<u8> = (0..(n % 90)).map(|i| (i * 31 + n * 7) as u8).collect();
            let _ = PointPartage::decoder(&format!("pt1.{}", data_encoding::BASE64URL_NOPAD.encode(&bruit)));
        }
    }

    #[test]
    fn tailles_et_formats() {
        let a = alice();
        let bob = Identite::generer("Bob Muster", 46.51, 6.62).unwrap();
        let carole = Identite::generer("Carole Rochat", 46.51, 6.62).unwrap();
        let parrainages = vec![
            bob.parrainer(&a.invitation(None, vec![]), &crate::rencontre::rencontre_entre(&bob, &a)).unwrap(),
            carole.parrainer(&a.invitation(None, vec![]), &crate::rencontre::rencontre_entre(&carole, &a)).unwrap(),
        ];
        // A short listing fits a sticker without sponsorships.
        let court = Point::signer(
            &a,
            1,
            0,
            None,
            BrouillonPoint::nouveau(
                "Perceuse à prêter",
                "Demandez-moi !",
                GenrePoint::Annonce {
                    prix_centimes: None,
                    don: false,
                    pret: true,
                },
            ),
        )
        .unwrap();
        let (code, laisses) = encoder_pour(&court, &parrainages, FormatQr::Autocollant).unwrap();
        assert!(code.len() <= QR_AUTOCOLLANT_MAX, "{}", code.len());
        assert!(laisses <= 2);
        // A full 280-character lost-cat text with two sponsorships fits a poster.
        let texte: String = "Chat tigré, collier rouge, très peureux. Vu pour la dernière fois près de la fontaine. Merci de ne pas le poursuivre et de m'écrire si vous le voyez. Récompense pour qui le retrouve, il s'appelle Filou et il a besoin de ses médicaments chaque soir, il manque beaucoup aux enfants. ".chars().take(POINT_TEXTE_MAX_CARACTERES).collect();
        let chat = Point::signer(
            &a,
            2,
            0,
            None,
            BrouillonPoint::nouveau(
                "Chat perdu : Filou",
                &texte,
                GenrePoint::Recherche {
                    quoi: QuoiRecherche::Animal,
                    perdu: true,
                },
            ),
        )
        .unwrap();
        // Since P0-4 a sponsorship carries its signed meeting, so the second one may be dropped.
        let (code, laisses) = encoder_pour(&chat, &parrainages, FormatQr::Affiche).unwrap();
        assert!(laisses <= 1, "{laisses}");
        assert!(code.len() <= QR_AFFICHE_MAX, "{}", code.len());
        // The richest variant that fits is chosen; a sticker drops what it must, or refuses.
        match encoder_pour(&chat, &parrainages, FormatQr::Autocollant) {
            Ok((code, _)) => assert!(code.len() <= QR_AUTOCOLLANT_MAX),
            Err(e) => assert!(e.to_string().contains("trop long")),
        }
    }

    #[test]
    fn adresses_reconnues() {
        assert!(contient_adresse_personnelle(
            "tilo-noeud1.eyJhYmMiOiAiZGVmIn0abcdefghij"
        ));
        assert!(contient_adresse_personnelle("appelle 10.0.0.12:4433"));
        assert!(contient_adresse_personnelle(
            "k51qzi5uqu5dlvj2baxnqndepeb86cbk3ng7n3i46uzyxzyqj2xjonzllnv0v8"
        ));
        assert!(!contient_adresse_personnelle(
            "Vélo 3 vitesses, 80 francs, rue du Bourg 12"
        ));
        assert!(!contient_adresse_personnelle("Ouvert 8:00-18:30, fermé le lundi"));
        assert!(domaine_valide("commune-x.ch"));
        assert!(!domaine_valide("Commune-X.ch"));
        assert!(!domaine_valide("10.0.0.1"));
    }
}
