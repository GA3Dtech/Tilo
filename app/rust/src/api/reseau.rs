//! Fonctions appelées depuis Flutter. flutter_rust_bridge génère le code Dart
//! correspondant : chaque fonction publique devient une fonction Dart asynchrone,
//! chaque struct publique une classe Dart.

use std::path::PathBuf;
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, Result};
use noeud::{ouvrir_stockage, Mode, Noeud};
use noyau::limites::DUREE_VIE_MS;
use noyau::{
    limites, maintenant_ms, Audience, Cercle, CleAuteur, Compte, Depot, Groupe, Lien, Post, Statut, TypeMedia,
};

/// Runtime tokio propre au pont : Iroh en a besoin, et les appels Flutter
/// arrivent sur des threads de travail ordinaires.
static RUNTIME: LazyLock<tokio::runtime::Runtime> =
    LazyLock::new(|| tokio::runtime::Runtime::new().expect("démarrage du runtime tokio"));
/// Le nœud vit aussi longtemps que l'appli : démarré une fois, jamais remplacé.
static NOEUD: OnceLock<Noeud> = OnceLock::new();

/// Intervalle de synchronisation automatique tant que l'appli est ouverte.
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
    /// Clé complète (hexadécimal), pour `classer`.
    pub cle: String,
    pub groupe: Option<String>,
    pub niveau: u8,
    pub en_pause: bool,
    pub distance_km: Option<f64>,
}

/// Un groupe jusqu'à un niveau : `Famille` niveau 1, etc.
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
    /// Auteur du post d'origine (pour un relais, celui qui l'a écrit).
    pub auteur: String,
    pub zone: String,
    pub texte: String,
    pub horodatage_ms: i64,
    pub media: Option<MediaVue>,
    pub relayable: bool,
    pub local: bool,
    pub de_moi: bool,
    /// « Contact direct · parrainé·e par … » ou « connu·e via … ».
    pub confiance: String,
    /// Prénoms de ceux qui ont relayé, de l'origine vers vous.
    pub chaine: Vec<String>,
    pub commentaire: Option<String>,
    pub en_vitrine: bool,
    pub peut_relayer: bool,
    /// Temps restant avant expiration (-1 si le post est en vitrine).
    pub expire_dans_ms: i64,
    /// À qui il s'adresse : « Famille 1 · 5 km à la ronde · #rust ».
    pub audience: String,
    pub modifie: bool,
    pub suspendu: bool,
    /// Pour mes posts : suspendu, en examen…
    pub etat: Option<String>,
}

/// Longueur maximale d'un post, pour le compteur de l'interface.
#[flutter_rust_bridge::frb(sync)]
pub fn limite_texte() -> u32 {
    limites::TEXTE_MAX_CARACTERES as u32
}

/// Ouvre le compte stocké dans `dossier` et démarre le nœud.
/// Renvoie `None` si aucun compte n'existe encore (écran de création).
pub fn demarrer(dossier: String) -> Result<Option<Profil>> {
    let dossier = PathBuf::from(dossier);
    let stockage = ouvrir_stockage(&dossier)?;
    if stockage.identite()?.is_none() {
        return Ok(None);
    }
    lancer(Compte::ouvrir(stockage)?, dossier).map(Some)
}

/// Crée le compte. La position sert seulement à calculer la zone de 5 km.
pub fn creer_compte(dossier: String, nom: String, latitude: f64, longitude: f64) -> Result<Profil> {
    if nom.split_whitespace().count() < 2 {
        return Err(anyhow!("indiquez votre prénom et votre nom"));
    }
    let dossier = PathBuf::from(dossier);
    let compte = Compte::creer(ouvrir_stockage(&dossier)?, &nom, latitude, longitude)?;
    lancer(compte, dossier)
}

fn lancer(compte: Compte, dossier: PathBuf) -> Result<Profil> {
    if NOEUD.get().is_some() {
        // Rechargement à chaud de l'interface : le nœud tourne déjà.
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
    // Synchronisation automatique en arrière-plan.
    RUNTIME.spawn(async {
        let mut minuteur = tokio::time::interval(SYNCHRO_AUTO);
        loop {
            minuteur.tick().await;
            let _ = synchroniser_interne().await;
        }
    });
    Ok(profil)
}

/// Votre invitation, à afficher en QR code.
pub fn mon_invitation() -> Result<String> {
    avec_noeud(|n| n.invitation())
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
    ContactVue {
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

/// Range un contact dans un groupe (ou aucun), au niveau 1 à 3.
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

/// Publie un post. `fichier` est l'image ou le GIF brut : il est allégé côté Rust.
/// Sans cercle ni rayon : tous mes contacts. `sujets` : publié aussi sur ces sujets publics.
pub fn publier(
    texte: String,
    fichier: Option<Vec<u8>>,
    relayable: bool,
    cercles: Vec<CercleVue>,
    rayon_km: Option<u16>,
    sujets: Vec<String>,
) -> Result<PostVue> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let mut liste = Vec::new();
        for c in cercles {
            liste.push(Cercle {
                groupe: groupe(&c.groupe)?,
                niveau: c.niveau,
            });
        }
        let audience = Audience {
            cercles: liste,
            rayon_km,
            sujets: sujets.iter().map(|s| noyau::normaliser_sujet(s)).collect(),
        };
        let post = compte.publier(&texte, fichier.as_deref(), relayable, audience)?;
        Ok(vue(&post, &compte))
    })
}

/// Modifie un de mes posts : la nouvelle version remplace l'ancienne partout.
pub fn modifier(id: String, texte: String) -> Result<PostVue> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let post = compte.modifier(&id, &texte, None)?;
        Ok(vue(&post, &compte))
    })
}

/// Suspend (ou réactive) un de mes posts.
pub fn suspendre(id: String, oui: bool) -> Result<()> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.suspendre(&id, oui)?))
}

/// Supprime un de mes posts, partout.
pub fn supprimer(id: String) -> Result<()> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.retirer(&id)?))
}

/// L'interrupteur général : tout le profil en pause, ou de nouveau actif.
pub fn mettre_en_pause(oui: bool) -> Result<()> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.mettre_en_pause(oui)?))
}

pub fn en_pause() -> Result<bool> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.en_pause()?))
}

/// Les posts les plus récents d'abord.
pub fn fil(limite: u32) -> Result<Vec<PostVue>> {
    avec_noeud(|n| {
        let compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(compte.fil(limite as usize)?.iter().map(|p| vue(p, &compte)).collect())
    })
}

/// Récupère tout de suite les posts des contacts. Renvoie le nombre de nouveaux posts.
pub fn synchroniser() -> Result<u32> {
    RUNTIME.block_on(synchroniser_interne())
}

async fn synchroniser_interne() -> Result<u32> {
    let noeud = NOEUD.get().ok_or_else(|| anyhow!("nœud non démarré"))?;
    Ok(noeud.synchroniser().await? as u32)
}

fn avec_noeud<T>(f: impl FnOnce(&Noeud) -> Result<T>) -> Result<T> {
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
    let confiance = compte
        .confiance(post)
        .map(|conf| {
            let parrains = if conf.parrains.is_empty() {
                String::new()
            } else {
                format!(" · parrainé·e par {}", conf.parrains.join(", "))
            };
            match conf.lien {
                Lien::Moi => format!("Vous{parrains}"),
                Lien::Contact => format!("Contact direct{parrains}"),
                Lien::ContactEnLigne => format!("Connu·e en ligne{parrains}"),
                Lien::ConnuVia(nom) => format!("Connu·e via {nom}"),
                Lien::ViaSujet(sujet) => format!("Inconnu·e · via #{sujet}{parrains}"),
                Lien::ViaQuartier => format!("Voisin·e · via « Autour de moi »{parrains}"),
                Lien::Inconnu => "Inconnu·e".into(),
            }
        })
        .unwrap_or_default();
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
        confiance,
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
            DUREE_VIE_MS.saturating_sub(age) as i64
        },
        audience: c.audience.decrire(),
        modifie: c.remplace.is_some(),
        suspendu: statut.is_some_and(|s| !s.visible()),
        etat: match statut {
            Some(Statut::Suspendu) => Some("Suspendu : invisible pour les autres".into()),
            Some(Statut::Moderation) => Some("Signalé : en examen par vos parrains".into()),
            _ => None,
        },
    }
}

/// Relaie un post de votre fil vers vos contacts, avec un commentaire facultatif.
pub fn relayer(id: String, commentaire: String) -> Result<PostVue> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let original = trouver(&compte, &id)?;
        let relais = compte.relayer(&original, &commentaire)?;
        Ok(vue(&relais, &compte))
    })
}

/// Range un de vos posts dans votre vitrine (ou l'en retire). Renvoie `true` s'il y est désormais.
pub fn basculer_vitrine(id: String) -> Result<bool> {
    avec_noeud(|n| Ok(n.compte.lock().map_err(|_| anyhow!("verrou"))?.basculer_vitrine(&id)?))
}

/// Masque l'auteur d'un post : ses posts ne s'affichent plus (il ne le sait pas).
pub fn masquer_auteur(id: String) -> Result<()> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        let auteur = trouver(&compte, &id)?.racine().contenu.auteur;
        Ok(compte.masquer(&auteur, true)?)
    })
}

fn trouver(compte: &Compte, id: &str) -> Result<Post> {
    compte
        .fil(usize::MAX)?
        .into_iter()
        .find(|p| p.id() == id)
        .ok_or_else(|| anyhow!("post introuvable"))
}

// --- 0.4 : messages directs, sauvegarde, score ---

pub struct MessageVue {
    pub de_moi: bool,
    pub texte: String,
    pub horodatage_ms: i64,
}

pub struct ConversationVue {
    /// Clé complète (hexadécimal) du contact.
    pub cle: String,
    pub nom: String,
    pub dernier: Option<String>,
    pub non_lus: u32,
}

pub struct ScoreVue {
    pub points: i64,
    pub palier: String,
    pub capacite_vitrine: u32,
    pub bloque_jusqu_ms: Option<i64>,
}

fn cle_de(hex: &str) -> Result<CleAuteur> {
    CleAuteur::depuis_hex(hex).ok_or_else(|| anyhow!("clé invalide"))
}

/// Mes conversations (tous mes contacts, les plus récentes d'abord).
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

/// Les messages échangés avec un contact ; les marque comme lus.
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

/// Écrit à un contact : le message part à sa prochaine synchronisation avec moi.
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

/// Écrit une sauvegarde chiffrée par `phrase` dans le fichier `chemin`.
pub fn sauvegarder(chemin: String, phrase: String) -> Result<u32> {
    avec_noeud(|n| {
        let octets = n.compte.lock().map_err(|_| anyhow!("verrou"))?.sauvegarder(&phrase)?;
        std::fs::write(&chemin, &octets)?;
        Ok(octets.len() as u32)
    })
}

pub fn score() -> Result<ScoreVue> {
    avec_noeud(|n| {
        let s = n.compte.lock().map_err(|_| anyhow!("verrou"))?.score()?;
        Ok(ScoreVue {
            points: s.points,
            palier: s.palier().to_string(),
            capacite_vitrine: s.capacite_vitrine() as u32,
            bloque_jusqu_ms: s.bloque().then_some(s.bloque_jusqu_a as i64),
        })
    })
}

/// Suivre « Autour de moi » dans un rayon (en km), ou arrêter.
pub fn suivre_quartier(rayon_km: Option<u16>) -> Result<()> {
    avec_noeud(|n| {
        Ok(n.compte
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .suivre_quartier(rayon_km)?)
    })
}

// --- Ordinateurs liés (l'appli dédoublée dans un navigateur) ---

pub struct AppareilLieVue {
    pub cle: String,
    pub nom: String,
    pub lecture_seule: bool,
    pub expire_le_ms: i64,
    pub derniere_activite_ms: i64,
}

/// Le téléphone a scanné le QR code affiché par l'ordinateur. Renvoie l'empreinte à
/// comparer avec celle affichée sur l'ordinateur avant de confirmer.
pub fn empreinte_liaison(code: String) -> Result<String> {
    Ok(noyau::DemandeLiaison::decoder(&code)?.empreinte())
}

/// Lie l'ordinateur (après comparaison des empreintes) pour 30 jours.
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
