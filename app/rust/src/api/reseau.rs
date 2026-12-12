//! Functions called from Flutter. flutter_rust_bridge generates the matching Dart
//! code: each public function becomes an async Dart function,
//! each public struct a Dart class.

use std::path::PathBuf;
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, Result};
use noeud::{ouvrir_stockage, Mode, Noeud};
use noyau::{
    limites, maintenant_ms, Audience, Cercle, CleAuteur, Compte, Depot, Genre, Liste, GenreAvance, Groupe, Langue, Lien, Palier,
    Parrainage, Post, Statut, TypeMedia,
};

/// Tokio runtime owned by the bridge: Iroh needs one, and Flutter calls
/// arrive on ordinary worker threads.
static RUNTIME: LazyLock<tokio::runtime::Runtime> =
    LazyLock::new(|| tokio::runtime::Runtime::new().expect("démarrage du runtime tokio"));
/// The node lives as long as the app: started once, never replaced.
static NOEUD: OnceLock<Noeud> = OnceLock::new();

/// Automatic sync interval while the app is open.
const SYNCHRO_AUTO: Duration = Duration::from_secs(30);

pub struct Profil {
    pub nom: String,
    pub zone: String,
    pub cle_courte: String,
}

pub struct ContactVue {
    pub nom: String,
    pub zone: String,
    pub cle_courte: String,
    /// Full key (hex), for `classer`.
    pub cle: String,
    pub groupe: Option<String>,
    pub niveau: u8,
    pub en_pause: bool,
    pub distance_km: Option<f64>,
    /// Names of the people who vouch for this contact.
    pub parrains: Vec<String>,
    /// I vouch for them.
    pub parraine_par_moi: bool,
    /// Met in person with a meeting signed by both: the only "met" that can be sponsored.
    /// `false`: known online (topic, `inv2` invitation), or met before 0.7 (`a_confirmer`).
    pub rencontre_en_vrai: bool,
    /// Marked "met" before 0.7: to confirm with a signed meeting at the next encounter.
    pub a_confirmer: bool,
    /// I signed my half without network and wait for their countersignature.
    pub rencontre_en_attente: bool,
    /// Date of our signed meeting.
    pub rencontre_le_ms: Option<i64>,
    /// Hidden: their posts no longer show (they are not told).
    pub masque: bool,
    /// Restricted: they receive nothing from me any more.
    pub restreint: bool,
    /// My private hashtags on them (Pro and Acquaintances only; never sent to anyone).
    pub etiquettes: Vec<String>,
    /// Can carry hashtags (filed in Pro or Acquaintances).
    pub etiquetable: bool,
    /// When I added them (milliseconds), if known.
    pub ajoute_le_ms: Option<i64>,
    /// Never filed by hand yet.
    pub a_classer: bool,
}

/// A group up to a level: `Famille` level 1, etc.
pub struct CercleVue {
    pub groupe: String,
    pub niveau: u8,
}

pub struct MediaVue {
    pub est_gif: bool,
    pub largeur: u32,
    pub hauteur: u32,
    pub donnees: Vec<u8>,
}

pub struct PostVue {
    pub id: String,
    /// Author of the original post (for a relay, whoever wrote it).
    pub auteur: String,
    pub zone: String,
    pub texte: String,
    pub horodatage_ms: i64,
    pub media: Option<MediaVue>,
    pub relayable: bool,
    pub local: bool,
    pub de_moi: bool,
    /// Full key (hex) of the original author, to open their page.
    pub cle_auteur: String,
    /// How I know the original author: "moi", "contact", "en_ligne" (contact known
    /// online), "via" (relayed by `lien_nom`), "sujet" (topic `lien_nom`), "quartier"
    /// (neighbourhood) or "inconnu". The UI builds the translated trust line.
    pub lien: String,
    pub lien_nom: Option<String>,
    /// Names of the author's known sponsors.
    pub parrains: Vec<String>,
    /// First names of those who relayed it, from the origin to you.
    pub chaine: Vec<String>,
    pub commentaire: Option<String>,
    pub en_vitrine: bool,
    pub peut_relayer: bool,
    /// Time left before expiry (-1 if the post is in the showcase).
    pub expire_dans_ms: i64,
    /// Audience, e.g. "Famille 1 · 5 km around · #rust" (UI text).
    pub audience: String,
    pub modifie: bool,
    pub suspendu: bool,
    /// For my posts: suspended, under review, …
    pub etat: Option<String>,
    /// Language of the original post (code: fr, it, de, gsw, en, es); `None` for older posts.
    pub langue: Option<String>,
    /// Kind of the original: "post", "discussion", "reponse", "article" or "votation".
    pub genre: String,
    /// Title of a discussion or an article.
    pub titre: Option<String>,
    /// Replies known for a discussion, oldest first.
    pub reponses: Vec<ReponseVue>,
    /// Ballot and count of a votation.
    pub votation: Option<VotationVue>,
    /// For my advanced publications: contacts that told me they did not accept it (their
    /// view of my tier or quota, P0-5).
    pub refus: u32,
}

/// A reply in a discussion.
pub struct ReponseVue {
    pub id: String,
    pub auteur: String,
    pub de_moi: bool,
    pub texte: String,
    pub horodatage_ms: i64,
}

/// A votation as this device sees it. Votes per option only once closed.
pub struct VotationVue {
    pub options: Vec<String>,
    pub cloture_ms: i64,
    pub cloturee: bool,
    pub votants: u32,
    /// Votes per option; empty while the votation is open.
    pub voix: Vec<u32>,
    /// My own choice, if I voted.
    pub mon_choix: Option<u8>,
    /// My ballot is missing from the author's signed result (it was not counted).
    pub mon_bulletin_omis: bool,
}

/// Length limits for the composer.
pub struct LimitesVue {
    pub texte: u32,
    pub article: u32,
    pub titre: u32,
    pub question: u32,
    pub option: u32,
    pub options_max: u32,
    pub reponses_par_discussion: u32,
}

/// Maximum post length, for the UI counter.
#[flutter_rust_bridge::frb(sync)]
pub fn limite_texte() -> u32 {
    limites::TEXTE_MAX_CARACTERES as u32
}

/// Length limits for every publication kind, for the composer's counters.
#[flutter_rust_bridge::frb(sync)]
pub fn limites_publication() -> LimitesVue {
    LimitesVue {
        texte: limites::TEXTE_MAX_CARACTERES as u32,
        article: limites::ARTICLE_MAX_CARACTERES as u32,
        titre: limites::TITRE_MAX_CARACTERES as u32,
        question: limites::VOTATION_QUESTION_MAX_CARACTERES as u32,
        option: limites::VOTATION_OPTION_MAX_CARACTERES as u32,
        options_max: limites::VOTATION_OPTIONS_MAX as u32,
        reponses_par_discussion: limites::REPONSES_PAR_DISCUSSION as u32,
    }
}

/// Opens the account stored in `dossier` and starts the node.
/// Returns `None` if no account exists yet (account creation screen).
pub fn demarrer(dossier: String) -> Result<Option<Profil>> {
    let dossier = PathBuf::from(dossier);
    let stockage = ouvrir_stockage(&dossier)?;
    if stockage.identite()?.is_none() {
        return Ok(None);
    }
    lancer(Compte::ouvrir(stockage)?, dossier).map(Some)
}

/// Creates the account. The location is only used to compute the 5 km area.
pub fn creer_compte(dossier: String, nom: String, latitude: f64, longitude: f64) -> Result<Profil> {
    if nom.split_whitespace().count() < 2 {
        return Err(anyhow!("indiquez votre prénom et votre nom"));
    }
    let dossier = PathBuf::from(dossier);
    let compte = Compte::creer(ouvrir_stockage(&dossier)?, &nom, latitude, longitude)?;
    lancer(compte, dossier)
}

/// Recreates the account from an encrypted backup file (see `sauvegarder`), on a
/// phone that has no account yet, then starts the node.
pub fn restaurer_compte(dossier: String, chemin: String, phrase: String) -> Result<Profil> {
    let octets = std::fs::read(&chemin)?;
    let dossier = PathBuf::from(dossier);
    let stockage = ouvrir_stockage(&dossier)?;
    if stockage.identite()?.is_some() {
        return Err(anyhow!("un compte existe déjà sur ce téléphone"));
    }
    let compte = Compte::restaurer(stockage, &octets, &phrase)?;
    lancer(compte, dossier)
}

/// Minimum length of a backup passphrase.
#[flutter_rust_bridge::frb(sync)]
pub fn phrase_min() -> u32 {
    noyau::sauvegarde::PHRASE_MIN as u32
}

/// Is this passphrase strong enough for a new backup? (length, words, variety)
#[flutter_rust_bridge::frb(sync)]
pub fn phrase_assez_forte(phrase: String) -> bool {
    noyau::sauvegarde::verifier_phrase(&phrase).is_ok()
}

/// A strong passphrase to write down (six pronounceable groups, about 75 bits).
#[flutter_rust_bridge::frb(sync)]
pub fn proposer_phrase() -> String {
    noyau::sauvegarde::phrase_generee()
}

fn lancer(compte: Compte, dossier: PathBuf) -> Result<Profil> {
    if NOEUD.get().is_some() {
        // UI hot reload: the node is already running.
        return avec_noeud(|n| {
            let c = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
            Ok(Profil {
                nom: c.identite().nom.clone(),
                zone: c.identite().zone.clone(),
                cle_courte: c.cle().court(),
            })
        });
    }
    let profil = Profil {
        nom: compte.identite().nom.clone(),
        zone: compte.identite().zone.clone(),
        cle_courte: compte.cle().court(),
    };
    let noeud = RUNTIME.block_on(async {
        let noeud = Noeud::demarrer(compte, &dossier, Mode::Internet, None).await?;
        noeud.attendre_en_ligne(Duration::from_secs(5)).await;
        anyhow::Ok(noeud)
    })?;
    NOEUD.set(noeud).map_err(|_| anyhow!("nœud déjà démarré"))?;
    // Automatic background sync.
    RUNTIME.spawn(async {
        let mut minuteur = tokio::time::interval(SYNCHRO_AUTO);
        loop {
            minuteur.tick().await;
            let _ = synchroniser_interne().await;
        }
    });
    Ok(profil)
}

/// Your online invitation (`inv2…`, valid 30 days, may be sent by chat): it creates an
/// online contact only, never "met".
pub fn mon_invitation() -> Result<String> {
    avec_noeud(|n| n.invitation())
}

// --- Proof of meeting ---

/// "Who signed this and since when": what my phone can verify itself about the other person.
pub struct ApercuVue {
    /// Full key (hex).
    pub cle: String,
    pub nom: String,
    pub zone: String,
    /// Six digits ("123 456").
    pub empreinte: String,
    pub deja_contact: bool,
    pub deja_rencontre: bool,
    /// My met contacts who vouch for this person.
    pub parrains_connus: Vec<String>,
    /// Oldest meeting countersigned by one of my met contacts.
    pub connu_depuis_ms: Option<i64>,
    /// "New to you: nobody you know has met this account".
    pub inconnu: bool,
}

/// A meeting in progress: who, and the 4 digits both screens must show.
pub struct RencontreVue {
    pub apercu: ApercuVue,
    pub sas: String,
    /// The other phone answered over the network (`false`: use the two-scan fallback).
    pub en_ligne: bool,
}

fn vue_apercu(a: noyau::rencontre::Apercu) -> ApercuVue {
    ApercuVue {
        inconnu: a.inconnu(),
        cle: a.cle.hex(),
        nom: a.nom,
        zone: a.zone,
        empreinte: a.empreinte,
        deja_contact: a.deja_contact,
        deja_rencontre: a.deja_rencontre,
        parrains_connus: a.parrains_connus,
        connu_depuis_ms: a.connu_depuis.map(|d| d as i64),
    }
}

fn cle_hex(cle: &str) -> Result<CleAuteur> {
    CleAuteur::depuis_hex(cle).ok_or_else(|| anyhow!("clé invalide"))
}

/// Before adding an online contact from an `inv2…` invitation: who signed it (nothing is
/// stored yet).
pub fn apercu_invitation(code: String) -> Result<ApercuVue> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let durable = noyau::InvitationDurable::decoder(&code)?;
        durable.verifier(maintenant_ms())?;
        let c = &durable.contenu;
        Ok(vue_apercu(compte.apercu(&c.cle, &c.nom, &c.zone, &c.parrainages)?))
    })
}

/// "Meet someone": my meeting code (`rdv1…`) to show as a QR code for 10 minutes.
pub fn montrer_rencontre() -> Result<String> {
    avec_noeud(|n| n.montrer_rencontre())
}

/// While my code is shown: the people who scanned it and wait for my decision.
pub fn rencontres_entrantes() -> Result<Vec<RencontreVue>> {
    avec_noeud(|n| {
        Ok(n.rencontres_entrantes()
            .into_iter()
            .map(|e| RencontreVue {
                apercu: vue_apercu(e.apercu),
                sas: e.sas,
                en_ligne: true,
            })
            .collect())
    })
}

/// I compared the digits: accept or refuse this person's meeting.
pub fn decider_rencontre(cle: String, oui: bool) -> Result<()> {
    avec_noeud(|n| n.decider_rencontre(&cle_hex(&cle)?, oui))
}

/// Is our meeting signed by both now? (shower's side, after accepting)
pub fn rencontre_conclue(cle: String) -> Result<bool> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(compte.contact(&cle_hex(&cle)?)?.is_some_and(|c| c.rencontre.is_some()))
    })
}

/// Scanned a `rdv1…` code: checks it and says hello to the other phone. Nothing is signed yet.
pub fn scanner_rencontre(code: String) -> Result<RencontreVue> {
    let noeud = NOEUD.get().ok_or_else(|| anyhow!("nœud non démarré"))?;
    let s = RUNTIME.block_on(noeud.scanner_rencontre(&code))?;
    Ok(RencontreVue {
        apercu: vue_apercu(s.apercu),
        sas: s.sas,
        en_ligne: s.en_ligne,
    })
}

/// The digits match and I confirm: both sign, over the network.
pub fn confirmer_rencontre(cle: String) -> Result<ContactVue> {
    let noeud = NOEUD.get().ok_or_else(|| anyhow!("nœud non démarré"))?;
    let cle = cle_hex(&cle)?;
    RUNTIME.block_on(noeud.confirmer_rencontre(&cle))?;
    let compte = noeud.compte.lock().map_err(|_| anyhow!("verrou"))?;
    let contact = compte.contact(&cle)?.ok_or_else(|| anyhow!("contact introuvable"))?;
    Ok(vue_contact(&compte, contact))
}

/// No network: my signed half as a code (`rdm1…`) for the other person to scan.
pub fn code_rencontre_sans_reseau(cle: String) -> Result<String> {
    avec_noeud(|n| n.code_rencontre_sans_reseau(&cle_hex(&cle)?))
}

/// Shower's side without network: scanned the other person's `rdm1…` code. Checks it and
/// shows who they are and the digits, before anything is signed.
pub fn lire_demi_rencontre(code: String) -> Result<RencontreVue> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let demi = compte.lire_demi_rencontre(&code)?;
        Ok(RencontreVue {
            apercu: vue_apercu(compte.apercu_invitation(&demi.invitation_b, &[])?),
            sas: demi.contenu.sas(),
            en_ligne: false,
        })
    })
}

/// The digits match: I countersign the other person's half. They receive the complete
/// meeting at their next sync with me.
pub fn conclure_demi_rencontre(code: String) -> Result<ContactVue> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let demi = compte.lire_demi_rencontre(&code)?;
        let rencontre = compte.conclure_rencontre(&demi)?;
        let autre = rencontre.contenu.b;
        let contact = compte.contact(&autre)?.ok_or_else(|| anyhow!("contact introuvable"))?;
        Ok(vue_contact(&compte, contact))
    })
}


pub fn ajouter_contact(invitation: String) -> Result<ContactVue> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let inv = compte.ajouter_contact(&invitation)?;
        let contact = compte
            .contact(&inv.cle)?
            .ok_or_else(|| anyhow!("contact introuvable"))?;
        Ok(vue_contact(&compte, contact))
    })
}

pub fn contacts() -> Result<Vec<ContactVue>> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(compte
            .contacts()?
            .into_iter()
            .map(|c| vue_contact(&compte, c))
            .collect())
    })
}

fn vue_contact(compte: &Compte, c: noyau::Contact) -> ContactVue {
    let moi = compte.cle();
    let masques = compte.liste(Liste::Masques).unwrap_or_default();
    let restreints = compte.liste(Liste::Restreints).unwrap_or_default();
    ContactVue {
        etiquettes: compte.etiquettes(&c.cle).unwrap_or_default(),
        etiquetable: noyau::etiquettes::groupe_etiquetable(c.groupe),
        ajoute_le_ms: compte.contact_ajoute_le(&c.cle).ok().flatten().map(|t| t as i64),
        a_classer: compte.contact_a_classer(&c.cle).unwrap_or(false),
        parrains: c.parrainages.iter().map(|p| p.contenu.nom_parrain.clone()).collect(),
        parraine_par_moi: c.parrainages.iter().any(|p| p.contenu.parrain == moi),
        rencontre_en_vrai: c.rencontre_prouvee(),
        a_confirmer: c.a_confirmer(),
        rencontre_en_attente: compte.rencontre_en_attente(&c.cle).unwrap_or(false),
        rencontre_le_ms: c.rencontre.as_ref().map(|r| r.horodatage() as i64),
        masque: masques.contains(&c.cle),
        restreint: restreints.contains(&c.cle),
        distance_km: noyau::geohash::distance_km(&compte.identite().zone, &c.zone),
        cle_courte: c.cle.court(),
        cle: c.cle.hex(),
        groupe: c.groupe.map(|g| g.nom().to_string()),
        niveau: c.niveau,
        en_pause: c.en_pause,
        nom: c.nom,
        zone: c.zone,
    }
}

fn groupe(nom: &str) -> Result<Groupe> {
    Groupe::TOUS
        .iter()
        .copied()
        .find(|g| g.nom().eq_ignore_ascii_case(nom))
        .ok_or_else(|| anyhow!("groupe inconnu : {nom}"))
}

/// Sets my private hashtags on a contact (Pro or Acquaintances). Returns them normalised.
pub fn definir_etiquettes(cle: String, etiquettes: Vec<String>) -> Result<Vec<String>> {
    avec_noeud(|n| {
        let cle = CleAuteur::depuis_hex(&cle).ok_or_else(|| anyhow!("clé invalide"))?;
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .definir_etiquettes(&cle, &etiquettes)?)
    })
}

/// My hashtags in use, most used first.
pub fn etiquettes_utilisees() -> Result<Vec<String>> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .etiquettes_utilisees()?
            .into_iter()
            .map(|(e, _)| e)
            .collect())
    })
}

/// Files a contact into a group (or none), at level 1 to 3.
pub fn classer(cle: String, groupe_nom: Option<String>, niveau: u8) -> Result<()> {
    avec_noeud(|n| {
        let cle = CleAuteur::depuis_hex(&cle).ok_or_else(|| anyhow!("clé invalide"))?;
        let g = groupe_nom.as_deref().map(groupe).transpose()?;
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .classer(&cle, g, niveau)?)
    })
}

/// Publishes a post. `fichier` is the raw image or GIF: it is shrunk on the Rust side.
/// With no circle or radius: all my contacts. `sujets`: also published on these public topics.
/// `langue` (code), when given, becomes the account language before publishing,
/// so the post is tagged with it.
pub fn publier(
    texte: String,
    fichier: Option<Vec<u8>>,
    relayable: bool,
    cercles: Vec<CercleVue>,
    rayon_km: Option<u16>,
    sujets: Vec<String>,
    langue: Option<String>,
) -> Result<PostVue> {
    let langue = langue.as_deref().map(langue_de).transpose()?;
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        if let Some(l) = langue {
            compte.definir_langue(l)?;
        }
        let audience = audience(cercles, rayon_km, &sujets)?;
        let post = compte.publier(&texte, fichier.as_deref(), relayable, audience)?;
        Ok(vue(&post, &compte))
    })
}

fn audience(cercles: Vec<CercleVue>, rayon_km: Option<u16>, sujets: &[String]) -> Result<Audience> {
    let mut liste = Vec::new();
    for c in cercles {
        liste.push(Cercle {
            groupe: groupe(&c.groupe)?,
            niveau: c.niveau,
        });
    }
    Ok(Audience {
        cercles: liste,
        rayon_km,
        sujets: sujets.iter().map(|s| noyau::normaliser_sujet(s)).collect(),
        points: vec![],
    })
}

/// Publishes an advanced kind, gated by the score tier and weekly quotas:
/// `genre` is "discussion" (title + opening text), "article" (title + long text,
/// optional picture) or "votation" (`texte` is the question, 2 to 5 `options`,
/// open for `duree_jours`, 1 to 14). Discussions and votations are not relayable.
#[allow(clippy::too_many_arguments)]
pub fn publier_avance(
    genre: String,
    titre: String,
    texte: String,
    options: Vec<String>,
    duree_jours: u32,
    fichier: Option<Vec<u8>>,
    relayable: bool,
    cercles: Vec<CercleVue>,
    rayon_km: Option<u16>,
    sujets: Vec<String>,
    langue: Option<String>,
) -> Result<PostVue> {
    let langue = langue.as_deref().map(langue_de).transpose()?;
    let media = fichier.as_deref().map(noyau::media::preparer).transpose()?;
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        if let Some(l) = langue {
            compte.definir_langue(l)?;
        }
        let audience = audience(cercles, rayon_km, &sujets)?;
        let post = match genre.as_str() {
            "discussion" => compte.publier_discussion(&titre, &texte, audience)?,
            "article" => compte.publier_article(&titre, &texte, media, relayable, audience)?,
            "votation" => {
                let options: Vec<&str> = options
                    .iter()
                    .map(|o| o.trim())
                    .filter(|o| !o.is_empty())
                    .collect();
                compte.publier_votation(&texte, &options, duree_jours as u64, audience)?
            }
            autre => return Err(anyhow!("genre inconnu : {autre}")),
        };
        Ok(vue(&post, &compte))
    })
}

/// Replies in a discussion (`id`: the discussion, or a relay of it).
pub fn repondre(id: String, texte: String) -> Result<()> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let discussion = trouver(&compte, &id)?;
        compte.repondre_discussion(&discussion, &texte)?;
        Ok(())
    })
}

/// Votes in a votation (`choix`: option index). One vote, final.
pub fn voter(id: String, choix: u8) -> Result<()> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let votation = trouver(&compte, &id)?;
        compte.voter(votation.racine(), choix)?;
        Ok(())
    })
}

/// Edits one of my posts: the new version replaces the old one everywhere.
pub fn modifier(id: String, texte: String) -> Result<PostVue> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let post = compte.modifier(&id, &texte, None)?;
        Ok(vue(&post, &compte))
    })
}

/// Suspends (or reactivates) one of my posts.
pub fn suspendre(id: String, oui: bool) -> Result<()> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.suspendre(&id, oui)?))
}

/// Deletes one of my posts, everywhere.
pub fn supprimer(id: String) -> Result<()> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.retirer(&id)?))
}

/// The master switch: the whole profile paused, or active again.
pub fn mettre_en_pause(oui: bool) -> Result<()> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.mettre_en_pause(oui)?))
}

pub fn en_pause() -> Result<bool> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.en_pause()?))
}

/// Most recent posts first.
pub fn fil(limite: u32) -> Result<Vec<PostVue>> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        // Replies are shown under their discussion, not in the feed.
        Ok(compte
            .fil(usize::MAX)?
            .iter()
            .filter(|p| !matches!(p.racine().contenu.genre, Genre::Reponse { .. }))
            .take(limite as usize)
            .map(|p| vue(p, &compte))
            .collect())
    })
}

/// Fetches contacts' posts right now. Returns the number of new posts.
pub fn synchroniser() -> Result<u32> {
    RUNTIME.block_on(synchroniser_interne())
}

async fn synchroniser_interne() -> Result<u32> {
    let noeud = NOEUD.get().ok_or_else(|| anyhow!("nœud non démarré"))?;
    Ok(noeud.synchroniser().await? as u32)
}

pub(crate) fn avec_noeud<T>(f: impl FnOnce(&Noeud) -> Result<T>) -> Result<T> {
    f(NOEUD.get().ok_or_else(|| anyhow!("nœud non démarré"))?)
}

fn vue(post: &Post, compte: &Compte) -> PostVue {
    let racine = post.racine();
    let c = &racine.contenu;
    let en_vitrine = compte.en_vitrine(post).unwrap_or(false);
    let statut = if post.contenu.auteur == compte.cle() {
        compte.statut(&post.id()).ok().flatten()
    } else {
        None
    };
    let age = maintenant_ms().saturating_sub(post.contenu.horodatage);
    let (lien, lien_nom, parrains) = match compte.confiance(post) {
        Ok(conf) => {
            let (code, nom) = match conf.lien {
                Lien::Moi => ("moi", None),
                Lien::Contact => ("contact", None),
                Lien::ContactAConfirmer => ("a_confirmer", None),
                Lien::ContactEnLigne => ("en_ligne", None),
                Lien::ConnuVia(nom) => ("via", Some(nom)),
                Lien::ViaSujet(sujet) => ("sujet", Some(sujet)),
                Lien::ViaQuartier => ("quartier", None),
                Lien::ViaPoint(titre) => ("point", Some(titre)),
                Lien::Passage { .. } => ("passage", None),
                Lien::Inconnu => ("inconnu", None),
            };
            (code.to_string(), nom, conf.parrains)
        }
        Err(_) => ("inconnu".to_string(), None, vec![]),
    };
    PostVue {
        id: post.id(),
        auteur: c.nom_auteur.clone(),
        zone: c.zone.clone(),
        texte: c.texte.clone(),
        horodatage_ms: post.contenu.horodatage as i64,
        media: c.media.as_ref().map(|m| MediaVue {
            est_gif: m.type_media == TypeMedia::Gif,
            largeur: m.largeur,
            hauteur: m.hauteur,
            donnees: m.donnees.clone(),
        }),
        relayable: c.relayable,
        local: c.audience.rayon_km.is_some(),
        de_moi: post.contenu.auteur == compte.cle(),
        cle_auteur: racine.contenu.auteur.hex(),
        lien,
        lien_nom,
        parrains,
        chaine: post
            .chaine_relais()
            .iter()
            .map(|n| n.split(' ').next().unwrap_or(n).to_string())
            .collect(),
        commentaire: post
            .contenu
            .relais_de
            .as_ref()
            .map(|_| post.contenu.texte.clone())
            .filter(|t| !t.is_empty()),
        en_vitrine,
        peut_relayer: compte.peut_relayer(post).is_ok(),
        expire_dans_ms: if en_vitrine {
            -1
        } else {
            post.duree_vie().saturating_sub(age) as i64
        },
        audience: c.audience.decrire(),
        modifie: c.remplace.is_some(),
        suspendu: statut.is_some_and(|s| !s.visible()),
        etat: match statut {
            Some(Statut::Suspendu) => Some("Suspendu : invisible pour les autres".into()),
            Some(Statut::Moderation) => Some("Un jury demande une modification : invisible pour les autres".into()),
            _ => None,
        },
        langue: post.langue().map(|l| l.code().to_string()),
        genre: match &c.genre {
            Genre::Post => "post",
            Genre::Discussion { .. } => "discussion",
            Genre::Reponse { .. } => "reponse",
            Genre::Article { .. } => "article",
            Genre::Votation { .. } => "votation",
        }
        .to_string(),
        titre: c.genre.titre().map(str::to_string),
        reponses: if matches!(c.genre, Genre::Discussion { .. }) {
            let moi = compte.cle();
            compte
                .reponses(&racine.id())
                .unwrap_or_default()
                .into_iter()
                .map(|r| ReponseVue {
                    id: r.id(),
                    auteur: r.contenu.nom_auteur.clone(),
                    de_moi: r.contenu.auteur == moi,
                    texte: r.contenu.texte.clone(),
                    horodatage_ms: r.contenu.horodatage as i64,
                })
                .collect()
        } else {
            vec![]
        },
        votation: compte.resultats(racine).ok().map(|r| VotationVue {
            options: r.options,
            cloture_ms: r.cloture as i64,
            cloturee: r.cloturee,
            votants: r.votants as u32,
            voix: r.voix.into_iter().map(|v| v as u32).collect(),
            mon_choix: r.mon_choix,
            mon_bulletin_omis: r.mon_bulletin_omis,
        }),
        refus: if post.contenu.auteur == compte.cle() {
            compte.refus_de(&post.id()).unwrap_or(0) as u32
        } else {
            0
        },
    }
}

/// Relays a post from your feed to your contacts, with an optional comment.
pub fn relayer(id: String, commentaire: String) -> Result<PostVue> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let original = trouver(&compte, &id)?;
        let relais = compte.relayer(&original, &commentaire)?;
        Ok(vue(&relais, &compte))
    })
}

/// Puts one of your posts in your showcase (or removes it). Returns `true` if it is now there.
pub fn basculer_vitrine(id: String) -> Result<bool> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.basculer_vitrine(&id)?))
}

/// Hides a post's author: their posts no longer show (they are not told).
pub fn masquer_auteur(id: String) -> Result<()> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let auteur = trouver(&compte, &id)?.racine().contenu.auteur;
        Ok(compte.masquer(&auteur, true)?)
    })
}

fn trouver(compte: &Compte, id: &str) -> Result<Post> {
    compte
        .fil_complet(usize::MAX)?
        .into_iter()
        .find(|p| p.id() == id)
        .ok_or_else(|| anyhow!("post introuvable"))
}

// --- 0.4: direct messages, backup, score ---

pub struct MessageVue {
    pub de_moi: bool,
    pub texte: String,
    pub horodatage_ms: i64,
}

pub struct ConversationVue {
    /// Full key (hex) of the contact.
    pub cle: String,
    pub nom: String,
    pub dernier: Option<String>,
    pub non_lus: u32,
}

pub struct ScoreVue {
    pub points: i64,
    /// Tier name in French (the reference language; the UI translates it).
    pub palier: String,
    pub capacite_vitrine: u32,
    /// Posts currently in my showcase.
    pub vitrine_utilisee: u32,
    pub bloque_jusqu_ms: Option<i64>,
    /// Next tier (French name) and its threshold; `None` at the top tier.
    pub palier_suivant: Option<String>,
    pub seuil_suivant: Option<i64>,
    pub sanctions: Vec<SanctionVue>,
}

pub struct SanctionVue {
    pub horodatage_ms: i64,
    /// Reason, as written by the core (French).
    pub motif: String,
    pub points: i64,
}

/// One score tier and what it unlocks, for the ladder shown on the "Me" screen.
pub struct PalierVue {
    /// French name (the UI translates it).
    pub nom: String,
    /// Lowest score of the tier (`None` for "on probation": any negative score).
    pub seuil: Option<i64>,
    pub capacite_vitrine: u32,
    pub discussions_semaine: u32,
    pub articles_semaine: u32,
    pub votations_semaine: u32,
    pub actuel: bool,
}

/// What I may publish now, for one advanced kind.
pub struct DroitVue {
    /// "discussion", "article" or "votation".
    pub genre: String,
    /// Allowed per rolling week at my tier (0 = not unlocked yet).
    pub quota: u32,
    pub utilises: u32,
    pub restants: u32,
    /// Tier from which this kind is available (French name).
    pub palier_requis: String,
    pub points_manquants: i64,
}

fn cle_de(hex: &str) -> Result<CleAuteur> {
    CleAuteur::depuis_hex(hex).ok_or_else(|| anyhow!("clé invalide"))
}

/// My conversations (all my contacts, most recent first).
pub fn conversations() -> Result<Vec<ConversationVue>> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(compte
            .conversations()?
            .into_iter()
            .map(|c| ConversationVue {
                cle: c.contact.cle.hex(),
                nom: c.contact.nom,
                dernier: c.dernier.map(|m| m.contenu.texte),
                non_lus: c.non_lus as u32,
            })
            .collect())
    })
}

/// Messages exchanged with a contact; marks them as read.
pub fn conversation(cle: String) -> Result<Vec<MessageVue>> {
    avec_noeud(|n| {
        let cle = cle_de(&cle)?;
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        compte.marquer_lu(&cle)?;
        let moi = compte.cle();
        Ok(compte
            .conversation(&cle)?
            .into_iter()
            .map(|m| MessageVue {
                de_moi: m.contenu.de == moi,
                texte: m.contenu.texte,
                horodatage_ms: m.contenu.horodatage as i64,
            })
            .collect())
    })
}

/// Writes to a contact: the message goes out at their next sync with me.
pub fn envoyer_message(cle: String, texte: String) -> Result<()> {
    avec_noeud(|n| {
        let cle = cle_de(&cle)?;
        n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .envoyer_message(&cle, &texte)?;
        Ok(())
    })
}

/// Writes a backup encrypted with `phrase` to the file `chemin`.
pub fn sauvegarder(chemin: String, phrase: String) -> Result<u32> {
    avec_noeud(|n| {
        let octets = n.compte.lock().map_err(|_| anyhow!("verrou"))?.sauvegarder(&phrase)?;
        std::fs::write(&chemin, &octets)?;
        Ok(octets.len() as u32)
    })
}

pub fn score() -> Result<ScoreVue> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let s = compte.score()?;
        let suivant = Palier::TOUS.into_iter().find(|p| *p > s.niveau());
        Ok(ScoreVue {
            points: s.points,
            palier: s.palier().to_string(),
            capacite_vitrine: s.capacite_vitrine() as u32,
            vitrine_utilisee: compte.vitrine()?.len() as u32,
            bloque_jusqu_ms: s.bloque().then_some(s.bloque_jusqu_a as i64),
            palier_suivant: suivant.map(|p| p.nom().to_string()),
            seuil_suivant: suivant.map(|p| p.seuil()),
            sanctions: s
                .sanctions
                .iter()
                .map(|x| SanctionVue {
                    horodatage_ms: x.horodatage as i64,
                    motif: x.motif.clone(),
                    points: x.points,
                })
                .collect(),
        })
    })
}

/// The tier ladder, lowest first, with what each tier unlocks.
pub fn paliers() -> Result<Vec<PalierVue>> {
    avec_noeud(|n| {
        let actuel = n.compte.lock().map_err(|_| anyhow!("verrou"))?.score()?.niveau();
        Ok(Palier::TOUS
            .into_iter()
            .map(|p| PalierVue {
                nom: p.nom().to_string(),
                seuil: (p != Palier::Sursis).then_some(p.seuil()),
                capacite_vitrine: p.capacite_vitrine() as u32,
                discussions_semaine: p.quota_hebdo(GenreAvance::Discussion) as u32,
                articles_semaine: p.quota_hebdo(GenreAvance::Article) as u32,
                votations_semaine: p.quota_hebdo(GenreAvance::Votation) as u32,
                actuel: p == actuel,
            })
            .collect())
    })
}

fn code_genre(g: GenreAvance) -> &'static str {
    match g {
        GenreAvance::Discussion => "discussion",
        GenreAvance::Article => "article",
        GenreAvance::Votation => "votation",
    }
}

/// Rights and weekly quotas for discussions, articles and votations at my tier.
pub fn droits_avances() -> Result<Vec<DroitVue>> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .droits_avances()?
            .into_iter()
            .map(|d| DroitVue {
                genre: code_genre(d.genre).to_string(),
                quota: d.quota as u32,
                utilises: d.utilises as u32,
                restants: d.restants() as u32,
                palier_requis: d.palier_requis.nom().to_string(),
                points_manquants: d.points_manquants,
            })
            .collect())
    })
}

// --- Public channels: topics and neighbourhood ---
// Prototype: following is recorded on the phone, but the channels' peer-to-peer
// rooms are not on the real network yet, so strangers' posts do not arrive.

/// Topics I follow (normalised, without '#').
pub fn sujets_suivis() -> Result<Vec<String>> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.sujets_suivis()?))
}

/// Follows (or unfollows) a topic.
pub fn suivre_sujet(sujet: String, oui: bool) -> Result<()> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.suivre(&sujet, oui)?))
}

/// Topics I currently publish on.
pub fn sujets_publies() -> Result<Vec<String>> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.sujets_publies()?))
}

/// Radius of "Around me" I follow, or `None`.
pub fn quartier() -> Result<Option<u16>> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.quartier()?))
}

/// The radii offered for "around me" (km).
#[flutter_rust_bridge::frb(sync)]
pub fn rayons_km() -> Vec<u16> {
    limites::RAYONS_KM.to_vec()
}

/// Follow "Around me" within a radius (in km), or stop.
pub fn suivre_quartier(rayon_km: Option<u16>) -> Result<()> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .suivre_quartier(rayon_km)?)
    })
}

// --- Linked computers (the app mirrored in a browser) ---

pub struct AppareilLieVue {
    pub cle: String,
    pub nom: String,
    pub lecture_seule: bool,
    pub expire_le_ms: i64,
    pub derniere_activite_ms: i64,
}

/// The phone scanned the QR code shown by the computer. Returns the fingerprint to
/// compare with the one shown on the computer before confirming.
pub fn empreinte_liaison(code: String) -> Result<String> {
    Ok(noyau::DemandeLiaison::decoder(&code)?.empreinte())
}

/// Links the computer (after comparing fingerprints): 30 days read-only, 7 days with full rights.
pub fn lier_ordinateur(code: String, lecture_seule: bool) -> Result<AppareilLieVue> {
    let noeud = NOEUD.get().ok_or_else(|| anyhow!("nœud non démarré"))?;
    let droits = if lecture_seule {
        noyau::Droits::Lecture
    } else {
        noyau::Droits::Complet
    };
    let lie = RUNTIME.block_on(noeud.accepter_liaison(&code, droits, noyau::pilotage::DUREE_LIAISON_MS))?;
    Ok(vue_lie(lie))
}

fn vue_lie(a: noyau::pilotage::AppareilLie) -> AppareilLieVue {
    AppareilLieVue {
        cle: a.cle_session.hex(),
        nom: a.nom_appareil,
        lecture_seule: a.droits == noyau::Droits::Lecture,
        expire_le_ms: a.expire_le as i64,
        derniere_activite_ms: a.derniere_activite as i64,
    }
}

pub fn appareils_lies() -> Result<Vec<AppareilLieVue>> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .appareils_lies()?
            .into_iter()
            .map(vue_lie)
            .collect())
    })
}

pub fn delier_ordinateur(cle: String) -> Result<()> {
    avec_noeud(|n| {
        let cle = cle_de(&cle)?;
        Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.delier_appareil(&cle)?)
    })
}

// --- Languages ---

fn langue_de(code: &str) -> Result<Langue> {
    Langue::depuis_code(code).ok_or_else(|| anyhow!("langue inconnue : {code}"))
}

/// Account language (code: fr, it, de, gsw, en, es), also the default language of my posts.
pub fn langue() -> Result<String> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .langue()?
            .code()
            .to_string())
    })
}

/// Sets the account language (code).
pub fn definir_langue(code: String) -> Result<()> {
    let l = langue_de(&code)?;
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.definir_langue(l)?))
}

/// Languages shown in the feed (codes); empty = all languages.
pub fn filtre_langues() -> Result<Vec<String>> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .filtre_langues()?
            .into_iter()
            .map(|l| l.code().to_string())
            .collect())
    })
}

/// Sets the feed's language filter (codes); empty = all languages.
pub fn definir_filtre_langues(codes: Vec<String>) -> Result<()> {
    let langues = codes.iter().map(|c| langue_de(c)).collect::<Result<Vec<_>>>()?;
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .definir_filtre_langues(&langues)?)
    })
}

// --- Personal node (Raspberry Pi) ---

/// My personal node, if paired: short network identifier, for display.
pub fn noeud_perso() -> Result<Option<String>> {
    avec_noeud(|n| {
        Ok(n.noeud_perso()?.map(|a| match noeud::decoder_adresse(&a) {
            Ok(adresse) => adresse.id.fmt_short().to_string(),
            Err(_) => "?".into(),
        }))
    })
}

/// Verification code of a scanned node code: the node's terminal shows the same one.
/// The app asks the person to compare them before handing over the account key.
#[flutter_rust_bridge::frb(sync)]
pub fn code_verification_noeud(code: String) -> Result<String> {
    noeud::code_de_verification(&code)
}

/// Pairs the personal node whose code was scanned (`tilo-noeud1.…`): it receives this
/// account's identity and a copy of everything, then serves my posts while the phone sleeps.
pub fn appairer_noeud_perso(code: String) -> Result<()> {
    RUNTIME.block_on(async {
        let noeud = NOEUD.get().ok_or_else(|| anyhow!("nœud non démarré"))?;
        tokio::time::timeout(Duration::from_secs(30), noeud.appairer_noeud(&code))
            .await
            .map_err(|_| anyhow!("le nœud ne répond pas"))?
    })
}

/// Stops using the personal node (it keeps its copy until it is reset).
pub fn oublier_noeud_perso() -> Result<()> {
    avec_noeud(|n| n.oublier_noeud())
}

// --- Sponsorship and protection ---

const PREFIXE_PARRAINAGE: &str = "par1";

/// Vouches for a contact met in person. Returns the signed sponsorship as a code
/// (QR) to show them: they record it with `recevoir_parrainage`, and it then
/// travels in their invitations and syncs ("sponsored by …").
pub fn parrainer(cle: String) -> Result<String> {
    avec_noeud(|n| {
        let cle = cle_de(&cle)?;
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let c = compte.contact(&cle)?.ok_or_else(|| anyhow!("contact introuvable"))?;
        let filleul = noyau::Invitation {
            cle: c.cle,
            nom: c.nom,
            zone: c.zone,
            adresse_reseau: c.adresse_reseau,
            parrainages: c.parrainages,
        };
        encoder_parrainage(&compte.parrainer(&filleul)?)
    })
}

fn encoder_parrainage(p: &Parrainage) -> Result<String> {
    Ok(format!(
        "{PREFIXE_PARRAINAGE}{}",
        data_encoding::BASE64URL_NOPAD.encode(&postcard::to_stdvec(p)?)
    ))
}

fn decoder_parrainage(code: &str) -> Result<Parrainage> {
    let corps = code
        .trim()
        .strip_prefix(PREFIXE_PARRAINAGE)
        .ok_or_else(|| anyhow!("ce n'est pas un code de parrainage"))?;
    let octets = data_encoding::BASE64URL_NOPAD.decode(corps.as_bytes())?;
    Ok(postcard::from_bytes(&octets)?)
}

/// Records a sponsorship someone gave me (the code from `parrainer`).
/// Returns the sponsor's name.
pub fn recevoir_parrainage(code: String) -> Result<String> {
    let parrainage = decoder_parrainage(&code)?;
    avec_noeud(|n| {
        n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .recevoir_parrainage(&parrainage)?;
        Ok(parrainage.contenu.nom_parrain)
    })
}

/// Names of the people who vouch for me.
pub fn mes_parrains() -> Result<Vec<String>> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .parrainages_recus()?
            .into_iter()
            .map(|p| p.contenu.nom_parrain)
            .collect())
    })
}

/// Hides (or shows again) a person: their posts no longer show; they are not told.
pub fn masquer(cle: String, oui: bool) -> Result<()> {
    avec_noeud(|n| {
        let cle = cle_de(&cle)?;
        Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.masquer(&cle, oui)?)
    })
}

/// Restricts (or not) a contact: they receive nothing from me any more, and what
/// they already have disappears at the next exchange.
pub fn restreindre(cle: String, oui: bool) -> Result<()> {
    avec_noeud(|n| {
        let cle = cle_de(&cle)?;
        Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.restreindre(&cle, oui)?)
    })
}

// --- Showcases and the main street ---

/// A showcase in the main street.
pub struct VitrineVue {
    pub cle: String,
    pub nom: String,
    pub zone: String,
    /// A contact (otherwise a neighbour known through the neighbourhood).
    pub contact: bool,
    pub posts: Vec<PostVue>,
}

/// A person's page: their showcase and their current posts.
pub struct PersonneVue {
    pub cle: String,
    pub nom: String,
    pub zone: String,
    pub moi: bool,
    pub contact: bool,
    pub distance_km: Option<f64>,
    pub vitrine: Vec<PostVue>,
    /// Current posts not in the showcase, newest first (replies excluded).
    pub posts: Vec<PostVue>,
}

/// The main street: every showcase I know of, contacts and neighbours.
pub fn rue_centrale() -> Result<Vec<VitrineVue>> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(compte
            .rue_centrale()?
            .into_iter()
            .map(|v| VitrineVue {
                cle: v.auteur.hex(),
                nom: v.nom,
                zone: v.zone,
                contact: v.contact,
                posts: v.posts.iter().map(|p| vue(p, &compte)).collect(),
            })
            .collect())
    })
}

/// A person's page (`cle`: full key in hex), or mine with `None`.
pub fn page_personne(cle: Option<String>) -> Result<PersonneVue> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let cle = match cle {
            Some(c) => cle_de(&c)?,
            None => compte.cle(),
        };
        let moi = cle == compte.cle();
        let posts: Vec<Post> = compte
            .posts_de(&cle)?
            .into_iter()
            .filter(|p| !matches!(p.contenu.genre, Genre::Reponse { .. }))
            .collect();
        let contact = compte.contact(&cle)?;
        let (nom, zone) = if moi {
            (compte.identite().nom.clone(), compte.identite().zone.clone())
        } else if let Some(c) = &contact {
            (c.nom.clone(), c.zone.clone())
        } else if let Some(p) = posts.first() {
            (p.contenu.nom_auteur.clone(), p.contenu.zone.clone())
        } else {
            return Err(anyhow!("personne inconnue"));
        };
        let mut vitrine = Vec::new();
        let mut courants = Vec::new();
        for p in &posts {
            if compte.en_vitrine(p)? {
                vitrine.push(vue(p, &compte));
            } else {
                courants.push(vue(p, &compte));
            }
        }
        Ok(PersonneVue {
            cle: cle.hex(),
            distance_km: if moi {
                None
            } else {
                noyau::geohash::distance_km(&compte.identite().zone, &zone)
            },
            nom,
            zone,
            moi,
            contact: contact.is_some(),
            vitrine,
            posts: courants,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_de_parrainage_aller_retour() {
        let creer = |nom: &str| {
            noyau::Compte::creer(Box::new(noyau::StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap()
        };
        let (mut parrain, mut filleul) = (creer("Anna Muster"), creer("Ben Beispiel"));
        noyau::rencontre::se_rencontrer(&mut parrain, &mut filleul).unwrap();
        let p = parrain.parrainer(&filleul.invitation_brute(None).unwrap()).unwrap();
        let code = encoder_parrainage(&p).unwrap();
        assert!(code.starts_with(PREFIXE_PARRAINAGE));
        let relu = decoder_parrainage(&code).unwrap();
        assert_eq!(relu, p);
        relu.verifier().unwrap();
        assert!(decoder_parrainage("inv1abc").is_err());
    }
}

// --- Sync journal (for testers) ---

pub struct EntreeJournalVue {
    /// Milliseconds since the epoch.
    pub horodatage: u64,
    pub ok: bool,
    /// Diagnostic text, in English.
    pub texte: String,
}

/// What the last sync rounds did, newest first.
pub fn journal_synchro() -> Result<Vec<EntreeJournalVue>> {
    avec_noeud(|n| {
        Ok(n.journal()
            .into_iter()
            .rev()
            .map(|e| EntreeJournalVue {
                horodatage: e.horodatage,
                ok: e.ok,
                texte: e.texte,
            })
            .collect())
    })
}

// --- 0.7: random jury (security brief P1-1) ---

/// A case I was drawn to judge. The reporter is never shown.
pub struct DossierVue {
    /// Case id (hex).
    pub id: String,
    pub auteur: String,
    pub texte: String,
    pub titre: Option<String>,
    /// Reason code: "haine", "harcelement", "arnaque", "fausse_information", "violence", "autre".
    pub motif: String,
    pub precision: String,
    /// 5, or 3 when few independent people live around the author.
    pub taille: u32,
    pub ouvert_le_ms: i64,
    /// My verdict if I already gave one: "maintenir", "retirer" or "modifier".
    pub mon_choix: Option<String>,
}

/// A jury decision about one of my posts.
pub struct DecisionVue {
    pub id: String,
    pub texte: String,
    /// "maintenir", "retirer" or "modifier".
    pub issue: String,
    /// What the jury asks me to change (for "modifier").
    pub modification: Option<String>,
    pub date_ms: i64,
    pub jures: u32,
    /// A valid contestation voids it.
    pub contestee: bool,
}

fn code_motif(m: noyau::Motif) -> &'static str {
    use noyau::Motif::*;
    match m {
        Haine => "haine",
        Harcelement => "harcelement",
        Arnaque => "arnaque",
        FausseInformation => "fausse_information",
        Violence => "violence",
        Autre => "autre",
    }
}

fn motif_de(code: &str) -> Result<noyau::Motif> {
    noyau::Motif::TOUS
        .into_iter()
        .find(|m| code_motif(*m) == code)
        .ok_or_else(|| anyhow!("motif inconnu"))
}

fn code_choix(c: &noyau::Choix) -> (&'static str, Option<String>) {
    match c {
        noyau::Choix::Maintenir => ("maintenir", None),
        noyau::Choix::Retirer => ("retirer", None),
        noyau::Choix::Modifier(t) => ("modifier", Some(t.clone())),
    }
}

fn id_dossier(hex: &str) -> Result<[u8; 32]> {
    data_encoding::HEXLOWER
        .decode(hex.as_bytes())
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| anyhow!("dossier invalide"))
}

/// Reason codes, in display order.
pub fn motifs_signalement() -> Vec<String> {
    noyau::Motif::TOUS.into_iter().map(|m| code_motif(m).to_string()).collect()
}

/// Reports a post: it disappears for me at once, and if enough independent people live
/// around its author, a jury is drawn and convened by sealed mail. Returns `jury:N` (N the
/// jury size), `pas_de_jury`, `deja_en_cours` or `deja_juge`.
pub fn signaler(id: String, motif: String, precision: String) -> Result<String> {
    let motif = motif_de(&motif)?;
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(match compte.signaler(&id, motif, &precision)? {
            noyau::IssueSignalement::JuryConvoque { taille } => format!("jury:{taille}"),
            noyau::IssueSignalement::PasDeJury => "pas_de_jury".into(),
            noyau::IssueSignalement::DejaEnCours => "deja_en_cours".into(),
            noyau::IssueSignalement::DejaJuge(_) => "deja_juge".into(),
        })
    })
}

/// The cases I was drawn to judge, still open.
pub fn dossiers_a_juger() -> Result<Vec<DossierVue>> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(compte
            .dossiers_a_juger()?
            .into_iter()
            .map(|d| DossierVue {
                id: data_encoding::HEXLOWER.encode(&d.dossier),
                auteur: d.post.contenu.nom_auteur.clone(),
                texte: d.post.contenu.texte.clone(),
                titre: d.post.contenu.genre.titre().map(str::to_string),
                motif: code_motif(d.motif).into(),
                precision: d.precision,
                taille: d.taille as u32,
                ouvert_le_ms: d.ouvert_le as i64,
                mon_choix: d.mon_choix.map(|c| code_choix(&c).0.to_string()),
            })
            .collect())
    })
}

/// My verdict on a case: "maintenir", "retirer" or "modifier" (with what to change).
pub fn juger(dossier: String, choix: String, modification: Option<String>) -> Result<()> {
    let id = id_dossier(&dossier)?;
    let choix = match choix.as_str() {
        "maintenir" => noyau::Choix::Maintenir,
        "retirer" => noyau::Choix::Retirer,
        "modifier" => noyau::Choix::Modifier(modification.unwrap_or_default()),
        _ => return Err(anyhow!("choix inconnu")),
    };
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.juger(&id, choix)?))
}

/// Jury decisions about my posts, most recent first.
pub fn decisions_sur_mes_posts() -> Result<Vec<DecisionVue>> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(compte
            .decisions_sur_moi()?
            .into_iter()
            .map(|(d, contestee)| {
                let (issue, modification) = code_choix(&d.issue);
                DecisionVue {
                    id: data_encoding::HEXLOWER.encode(&d.id()),
                    texte: d.dossier.post.contenu.texte.clone(),
                    issue: issue.into(),
                    modification,
                    date_ms: d.date() as i64,
                    jures: d.dossier.jury.len() as u32,
                    contestee,
                }
            })
            .collect())
    })
}
