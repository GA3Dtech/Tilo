//! Tilo points for Flutter (`docs/design/points-tilo.md`): scan a point and show its signer
//! card, follow it, create, renew, withdraw and print points.
//!
//! Prototype: point rooms (gossip) are not on the real network yet, so revisions,
//! withdrawals and channel posts of other people's points only arrive through contacts.

use anyhow::{anyhow, Result};
use noyau::carte::{texte_empreinte, LienSignataire};
use noyau::points::{
    encoder_pour, BrouillonPoint, FormatQr, GenreLieu, GenrePoint, IdPoint, MotifRetrait, QuoiRecherche, TypePoint,
    VISIONNEUSE,
};
use noyau::{maintenant_ms, Audience, CarteSignataire, Compte, Langue, PointConnu};

use super::reseau::avec_noeud;

fn avec_compte<T>(f: impl FnOnce(&mut Compte) -> Result<T>) -> Result<T> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        f(&mut compte)
    })
}

/// A point as the app shows it.
pub struct PointVue {
    /// Hex id.
    pub id: String,
    pub titre: String,
    pub texte: String,
    /// "annonce", "recherche", "vitrine", "lieu", "question" or "article".
    pub genre: String,
    /// For a place: "immeuble", "sentier", "cabane", "boite_a_livres", "pilier", "evenement",
    /// "club" or "autre".
    pub lieu: Option<String>,
    pub prix_centimes: Option<u32>,
    pub don: bool,
    pub pret: bool,
    /// Lost (true) or found (false), for a lost / found point.
    pub perdu: bool,
    pub animal: bool,
    pub horaires: Option<String>,
    pub options: Vec<String>,
    pub cloture_ms: Option<i64>,
    /// Name as signed.
    pub auteur: String,
    pub cle_auteur: String,
    pub de_moi: bool,
    pub zone: String,
    /// Language code of the point (its printed fingerprint words are in this language).
    pub langue: String,
    pub signe_le_ms: i64,
    pub expire_le_ms: i64,
    pub vivant: bool,
    /// "vendu", "trouve" or "retire".
    pub retrait: Option<String>,
    pub suivi: bool,
    pub domaine: Option<String>,
    /// Texts posted in the point's channel, newest first.
    pub nouvelles: Vec<String>,
}

/// The signer card, always shown before acting on a scanned point.
pub struct CarteVue {
    pub nom: String,
    pub cle: String,
    /// "moi", "contact", "verifie" (domain in `lien_nom`), "connu_via", "parraine" (sponsor in
    /// `lien_nom`) or "inconnu".
    pub lien: String,
    pub lien_nom: Option<String>,
    /// Three-word fingerprint in the interface language, and as printed (point's language).
    pub mots: String,
    pub mots_affiche: String,
    pub parrains: Vec<String>,
    pub parrains_connus: Vec<String>,
    pub connu_depuis_ms: Option<i64>,
    /// Key known for less than 30 days.
    pub compte_recent: bool,
    pub domaine: Option<String>,
    pub domaine_verifie: bool,
    /// Another key signed this place before: their name (red warning).
    pub alerte_ancien_nom: Option<String>,
    pub expire: bool,
    pub retrait: Option<String>,
    pub revision_plus_recente: bool,
}

pub struct ScanVue {
    pub point: PointVue,
    pub carte: CarteVue,
}

/// What I may create, for one kind.
pub struct DroitPointVue {
    pub genre: String,
    pub quota: u32,
    pub utilises: u32,
    /// French name of the tier that unlocks it.
    pub palier_requis: String,
    pub points_manquants: i64,
}

/// A print-ready code.
pub struct ImpressionVue {
    /// Full URL to put in the QR (viewer + `#pt1.…`).
    pub url: String,
    pub caracteres: u32,
    /// Sponsorships left out so it fits the format.
    pub parrainages_laisses: u32,
    /// My fingerprint in the point's language, printed under the QR.
    pub mots: String,
}

fn nom_genre(g: &GenrePoint) -> &'static str {
    match g.type_point() {
        TypePoint::Annonce => "annonce",
        TypePoint::Recherche => "recherche",
        TypePoint::Vitrine => "vitrine",
        TypePoint::Lieu => "lieu",
        TypePoint::Question => "question",
        TypePoint::Article => "article",
    }
}

fn nom_lieu(l: GenreLieu) -> &'static str {
    match l {
        GenreLieu::Immeuble => "immeuble",
        GenreLieu::Sentier => "sentier",
        GenreLieu::Cabane => "cabane",
        GenreLieu::BoiteALivres => "boite_a_livres",
        GenreLieu::Pilier => "pilier",
        GenreLieu::Evenement => "evenement",
        GenreLieu::Club => "club",
        GenreLieu::Autre => "autre",
    }
}

fn lieu_depuis(nom: &str) -> GenreLieu {
    GenreLieu::TOUS
        .into_iter()
        .find(|l| nom_lieu(*l) == nom)
        .unwrap_or(GenreLieu::Autre)
}

fn nom_motif(m: MotifRetrait) -> String {
    match m {
        MotifRetrait::Vendu => "vendu",
        MotifRetrait::Trouve => "trouve",
        MotifRetrait::Retire => "retire",
    }
    .into()
}

fn id_de(hex: &str) -> Result<IdPoint> {
    IdPoint::depuis_hex(hex).ok_or_else(|| anyhow!("point invalide"))
}

fn vue_point(compte: &Compte, c: &PointConnu) -> PointVue {
    let p = &c.point().contenu;
    let id = c.id();
    let (mut lieu, mut prix, mut don, mut pret, mut perdu, mut animal, mut horaires, mut options, mut cloture) =
        (None, None, false, false, false, false, None, vec![], None);
    match &p.genre {
        GenrePoint::Annonce {
            prix_centimes,
            don: d,
            pret: pr,
        } => {
            prix = *prix_centimes;
            don = *d;
            pret = *pr;
        }
        GenrePoint::Recherche { quoi, perdu: pe } => {
            perdu = *pe;
            animal = *quoi == QuoiRecherche::Animal;
        }
        GenrePoint::Vitrine { horaires: h } => horaires = h.clone(),
        GenrePoint::Lieu { lieu: l, .. } => lieu = Some(nom_lieu(*l).to_string()),
        GenrePoint::Question { options: o, cloture: cl } => {
            options = o.clone();
            cloture = Some(*cl as i64);
        }
        GenrePoint::Article { .. } => {}
    }
    PointVue {
        id: id.hex(),
        titre: p.titre.clone(),
        texte: p.texte.clone(),
        genre: nom_genre(&p.genre).into(),
        lieu,
        prix_centimes: prix,
        don,
        pret,
        perdu,
        animal,
        horaires,
        options,
        cloture_ms: cloture,
        auteur: p.nom_auteur.clone(),
        cle_auteur: p.auteur.hex(),
        de_moi: p.auteur == compte.cle(),
        zone: p.zone.clone(),
        langue: p.langue.code().into(),
        signe_le_ms: p.horodatage as i64,
        expire_le_ms: p.expire_le as i64,
        vivant: c.vivant(maintenant_ms()),
        retrait: c.retrait.as_ref().map(|r| nom_motif(r.contenu.motif)),
        suivi: compte.points_suivis().unwrap_or_default().contains(&id),
        domaine: p.domaine.clone(),
        nouvelles: compte
            .posts_du_point(&id)
            .unwrap_or_default()
            .iter()
            .map(|q| q.contenu.texte.clone())
            .collect(),
    }
}

fn vue_carte(compte: &Compte, carte: &CarteSignataire, langue_point: Langue) -> CarteVue {
    let (lien, lien_nom) = match &carte.lien {
        LienSignataire::Moi => ("moi", None),
        LienSignataire::Contact => ("contact", None),
        LienSignataire::VerifieVia(d) => ("verifie", Some(d.clone())),
        LienSignataire::ConnuVia(n) => ("connu_via", Some(n.clone())),
        LienSignataire::ParraineParConnu(n) => ("parraine", Some(n.clone())),
        LienSignataire::Inconnu => ("inconnu", None),
    };
    let langue = compte.langue().unwrap_or_default();
    CarteVue {
        nom: carte.nom.clone(),
        cle: carte.cle.hex(),
        lien: lien.into(),
        lien_nom,
        mots: carte.mots(langue).join(" · "),
        mots_affiche: carte.mots(langue_point).join(" · "),
        parrains: carte.parrains.clone(),
        parrains_connus: carte.parrains_connus.clone(),
        connu_depuis_ms: carte.connu_depuis.map(|t| t as i64),
        compte_recent: carte.compte_recent,
        domaine: carte.domaine.clone(),
        domaine_verifie: carte.verification.is_some(),
        alerte_ancien_nom: carte.alerte_autocollant.as_ref().map(|a| a.nom.clone()),
        expire: carte.expire,
        retrait: carte.retrait.map(nom_motif),
        revision_plus_recente: carte.revision_plus_recente,
    }
}

/// Is this scanned text a Tilo point (`https://…#pt1.…` from any host, or a bare `pt1.…`)?
#[flutter_rust_bridge::frb(sync)]
pub fn est_un_point(texte: String) -> bool {
    noyau::points::est_un_point(&texte)
}

/// A point was scanned: checks it, returns the signer card (computed from what was known
/// before the scan) and the point, and keeps it (without following it).
pub fn scanner_point(code: String) -> Result<ScanVue> {
    avec_compte(|compte| {
        let (partage, carte) = compte.scanner_point(&code)?;
        let langue_point = partage.point.contenu.langue;
        let id = partage.point.id();
        let point = match compte.point(&id)? {
            Some(c) => vue_point(compte, &c),
            // Not kept (expired, too many from this author): still shown.
            None => vue_point(
                compte,
                &PointConnu {
                    partage,
                    retrait: None,
                    recu_le: maintenant_ms(),
                },
            ),
        };
        Ok(ScanVue {
            carte: vue_carte(compte, &carte, langue_point),
            point,
        })
    })
}

/// A known point with its signer card.
pub fn ouvrir_point(id: String) -> Result<ScanVue> {
    avec_compte(|compte| {
        let c = compte.point(&id_de(&id)?)?.ok_or_else(|| anyhow!("point inconnu"))?;
        let carte = compte.carte_signataire(&c.partage)?;
        Ok(ScanVue {
            carte: vue_carte(compte, &carte, c.point().contenu.langue),
            point: vue_point(compte, &c),
        })
    })
}

/// Every point I know (mine included), newest first.
pub fn points() -> Result<Vec<PointVue>> {
    avec_compte(|compte| {
        Ok(compte
            .points_connus()?
            .iter()
            .map(|c| vue_point(compte, c))
            .collect())
    })
}

pub fn suivre_point(id: String, oui: bool) -> Result<()> {
    avec_compte(|compte| Ok(compte.suivre_point(&id_de(&id)?, oui)?))
}

/// My rights for every kind of point (quotas and tier gates).
pub fn droits_points() -> Result<Vec<DroitPointVue>> {
    avec_compte(|compte| {
        Ok(compte
            .droits_points()?
            .into_iter()
            .map(|d| DroitPointVue {
                genre: match d.genre {
                    TypePoint::Annonce => "annonce",
                    TypePoint::Recherche => "recherche",
                    TypePoint::Vitrine => "vitrine",
                    TypePoint::Lieu => "lieu",
                    TypePoint::Question => "question",
                    TypePoint::Article => "article",
                }
                .into(),
                quota: d.quota as u32,
                utilises: d.utilises as u32,
                palier_requis: d.palier_requis.nom().into(),
                points_manquants: d.points_manquants,
            })
            .collect())
    })
}

/// Creates and signs a point. `genre`: "vente", "don", "pret", "perdu", "trouve",
/// "vitrine", "lieu" (with `lieu`) or "question" (with `options` and `jours`).
#[allow(clippy::too_many_arguments)]
pub fn creer_point(
    genre: String,
    titre: String,
    texte: String,
    prix_centimes: Option<u32>,
    animal: bool,
    horaires: Option<String>,
    lieu: Option<String>,
    options: Vec<String>,
    jours: u32,
) -> Result<PointVue> {
    let g = match genre.as_str() {
        "vente" => GenrePoint::Annonce {
            prix_centimes,
            don: false,
            pret: false,
        },
        "don" => GenrePoint::Annonce {
            prix_centimes: None,
            don: true,
            pret: false,
        },
        "pret" => GenrePoint::Annonce {
            prix_centimes: None,
            don: false,
            pret: true,
        },
        "perdu" | "trouve" => GenrePoint::Recherche {
            quoi: if animal {
                QuoiRecherche::Animal
            } else {
                QuoiRecherche::Objet
            },
            perdu: genre == "perdu",
        },
        "vitrine" => GenrePoint::Vitrine {
            horaires: horaires.filter(|h| !h.trim().is_empty()),
        },
        "lieu" => GenrePoint::Lieu {
            lieu: lieu_depuis(lieu.as_deref().unwrap_or("autre")),
            ferme: false,
        },
        "question" => GenrePoint::Question {
            options: options
                .into_iter()
                .map(|o| o.trim().to_string())
                .filter(|o| !o.is_empty())
                .collect(),
            cloture: maintenant_ms() + jours.clamp(1, 14) as u64 * 24 * 3600 * 1000,
        },
        _ => return Err(anyhow!("genre de point inconnu")),
    };
    avec_compte(|compte| {
        let partage = compte.creer_point(BrouillonPoint::nouveau(&titre, &texte, g))?;
        let c = compte.point(&partage.point.id())?.ok_or_else(|| anyhow!("point introuvable"))?;
        Ok(vue_point(compte, &c))
    })
}

/// Renews one of my points for a full lifetime (counts in the weekly quota).
pub fn renouveler_point(id: String) -> Result<()> {
    avec_compte(|compte| {
        compte.renouveler_point(&id_de(&id)?)?;
        Ok(())
    })
}

/// Ends one of my points: `motif` is "vendu", "trouve" or "retire".
pub fn retirer_point(id: String, motif: String) -> Result<()> {
    let m = match motif.as_str() {
        "vendu" => MotifRetrait::Vendu,
        "trouve" => MotifRetrait::Trouve,
        _ => MotifRetrait::Retire,
    };
    avec_compte(|compte| {
        compte.retirer_point(&id_de(&id)?, m)?;
        Ok(())
    })
}

/// Posts a short update in a point's channel (mine, or an open place).
pub fn publier_dans_point(id: String, texte: String) -> Result<()> {
    avec_compte(|compte| {
        compte.publier(&texte, None, false, Audience::point(id_de(&id)?))?;
        Ok(())
    })
}

/// The code to print for one of my points: `format` is "autocollant", "a6", "affiche" or "ecran".
pub fn imprimer_point(id: String, format: String) -> Result<ImpressionVue> {
    let f = match format.as_str() {
        "autocollant" => FormatQr::Autocollant,
        "a6" => FormatQr::A6,
        "ecran" => FormatQr::Ecran,
        _ => FormatQr::Affiche,
    };
    avec_compte(|compte| {
        let partage = compte.partage_point(&id_de(&id)?)?;
        let (code, laisses) = encoder_pour(&partage.point, &partage.parrainages, f)?;
        Ok(ImpressionVue {
            url: format!("{VISIONNEUSE}#{code}"),
            caracteres: code.len() as u32,
            parrainages_laisses: laisses as u32,
            mots: texte_empreinte(&compte.cle(), partage.point.contenu.langue),
        })
    })
}

/// Records the `.well-known/tilo.json` fetched by the app for a point's claimed domain.
/// Returns whether the key is listed (and not revoked).
pub fn enregistrer_verification(domaine: String, cle: String, json: String) -> Result<bool> {
    let cle = noyau::CleAuteur::depuis_hex(&cle).ok_or_else(|| anyhow!("clé invalide"))?;
    avec_compte(|compte| Ok(compte.enregistrer_verification(&domaine, &cle, &json).is_ok()))
}

/// Where to fetch a domain's keys (https only).
#[flutter_rust_bridge::frb(sync)]
pub fn url_tilo_json(domaine: String) -> String {
    noyau::institution::url_tilo_json(&domaine).unwrap_or_default()
}

/// `true` only the first time (one-time offers, e.g. reading the clipboard after installing).
pub fn premiere_fois(quoi: String) -> Result<bool> {
    avec_compte(|compte| Ok(compte.premiere_fois(&quoi)?))
}
