//! Replies to Tilo points and passage contacts for Flutter (`docs/design/points-tilo.md` §7):
//! contact the seller, "I saw it" on a lost/found poster, vote on a place question, and the
//! limited, expiring conversations with strangers that follow. Envelopes are sealed for their
//! recipient and travel through a shared contact (normal sync) or the point's community
//! mailbox (visited at each sync round; its address comes from its announcement).

use anyhow::{anyhow, Result};
use noyau::boite::{AnnonceBoite, CHEMIN_ANNONCE};
use noyau::points::IdPoint;
use noyau::{CleAuteur, Compte, GenreRetour};

use super::reseau::avec_noeud;

fn avec_compte<T>(f: impl FnOnce(&mut Compte) -> Result<T>) -> Result<T> {
    avec_noeud(|n| {
        let mut compte = n.compte.lock().map_err(|_| anyhow!("verrou"))?;
        f(&mut compte)
    })
}

fn id_point(id: &str) -> Result<IdPoint> {
    IdPoint::depuis_hex(id).ok_or_else(|| anyhow!("identifiant de point invalide"))
}

fn cle(hex: &str) -> Result<CleAuteur> {
    CleAuteur::depuis_hex(hex).ok_or_else(|| anyhow!("clé invalide"))
}

/// One line of a passage conversation.
pub struct MessagePassageVue {
    pub de_moi: bool,
    pub horodatage_ms: i64,
    /// "contact", "vu", "vote" or "message".
    pub genre: String,
    pub texte: String,
}

/// A stranger I exchange with about a point. Always shown as "you do not know this person";
/// sponsorships are never shown.
pub struct PassageVue {
    pub cle: String,
    /// Name as signed (unverified).
    pub nom: String,
    pub point_id: String,
    pub titre_point: String,
    /// The point is mine (they scanned it).
    pub mon_point: bool,
    pub expire_le_ms: i64,
    /// A contact of mine who carried their first message.
    pub connu_via: Option<String>,
    /// Messages I may still send this week.
    pub restants: u32,
    pub messages: Vec<MessagePassageVue>,
}

/// Votes on one of my place questions.
pub struct VotesVue {
    pub options: Vec<String>,
    pub voix: Vec<u32>,
    pub votants: u32,
    pub votants_connus: u32,
    pub cloturee: bool,
}

fn vue_message(de_moi: bool, horodatage: u64, genre: &GenreRetour) -> MessagePassageVue {
    let (nom, texte) = match genre {
        GenreRetour::Contact { texte } => ("contact", texte.clone()),
        GenreRetour::Vu { texte, .. } => ("vu", texte.clone()),
        GenreRetour::Vote { choix } => ("vote", (choix + 1).to_string()),
        GenreRetour::Message { texte } => ("message", texte.clone()),
    };
    MessagePassageVue {
        de_moi,
        horodatage_ms: horodatage as i64,
        genre: nom.into(),
        texte,
    }
}

/// My live passage contacts, most recent first.
pub fn passages() -> Result<Vec<PassageVue>> {
    avec_compte(|c| {
        let mut sortie = Vec::new();
        for p in c.passages()? {
            sortie.push(PassageVue {
                cle: p.cle.hex(),
                nom: p.nom.clone(),
                point_id: p.point.hex(),
                titre_point: p.titre_point.clone(),
                mon_point: p.mon_point,
                expire_le_ms: p.expire_le as i64,
                connu_via: p.connu_via.clone(),
                restants: c.messages_passage_restants(&p.cle)? as u32,
                messages: c
                    .conversation_passage(&p.cle)?
                    .iter()
                    .map(|m| vue_message(m.de_moi, m.horodatage, &m.genre))
                    .collect(),
            });
        }
        Ok(sortie)
    })
}

/// Contacts the author of a point I scanned (listing, shop window, place).
pub fn contacter_point(id: String, texte: String) -> Result<()> {
    avec_compte(|c| Ok(c.contacter_point(&id_point(&id)?, &texte).map(|_| ())?))
}

/// "I saw it" on a lost/found point, with my 5 km zone.
pub fn signaler_vu(id: String, texte: String) -> Result<()> {
    avec_compte(|c| {
        let zone = c.identite().zone.clone();
        Ok(c.signaler_vu(&id_point(&id)?, &texte, Some(zone)).map(|_| ())?)
    })
}

/// Votes on a place question (consultative, signed, visible to the author). Once.
pub fn voter_point(id: String, choix: u8) -> Result<()> {
    avec_compte(|c| Ok(c.voter_point(&id_point(&id)?, choix).map(|_| ())?))
}

pub fn mon_vote_point(id: String) -> Result<Option<u8>> {
    avec_compte(|c| Ok(c.mon_vote_point(&id_point(&id)?)?))
}

/// The tally of one of my place questions (`None` for someone else's).
pub fn votes_point(id: String) -> Result<Option<VotesVue>> {
    avec_compte(|c| {
        Ok(c.votes_point(&id_point(&id)?)?.map(|v| VotesVue {
            options: v.options,
            voix: v.voix.iter().map(|n| *n as u32).collect(),
            votants: v.votants as u32,
            votants_connus: v.votants_connus as u32,
            cloturee: v.cloturee,
        }))
    })
}

/// Writes to a passage contact, within the weekly allowance.
pub fn ecrire_passage(cle_hex: String, texte: String) -> Result<()> {
    avec_compte(|c| Ok(c.ecrire_passage(&cle(&cle_hex)?, &texte).map(|_| ())?))
}

/// Ends a passage contact at once and hides the key.
pub fn terminer_passage(cle_hex: String) -> Result<()> {
    avec_compte(|c| Ok(c.terminer_passage(&cle(&cle_hex)?)?))
}

/// Mailboxes I need whose network address I do not know yet.
pub fn boites_sans_adresse() -> Result<Vec<String>> {
    avec_compte(|c| {
        let mut sortie = Vec::new();
        for url in c.boites_a_visiter()? {
            if c.adresse_boite(&url)?.is_none() {
                sortie.push(url);
            }
        }
        Ok(sortie)
    })
}

/// Where to fetch a mailbox's announcement (https, no redirect).
pub fn url_annonce_boite(url: String) -> String {
    format!("{}{CHEMIN_ANNONCE}", url.trim_end_matches('/'))
}

/// Records a mailbox's address from its announcement. Returns `false` if it names another URL.
pub fn enregistrer_annonce_boite(url: String, json: String) -> Result<bool> {
    let Ok(annonce) = AnnonceBoite::lire(&json, &url) else {
        return Ok(false);
    };
    avec_compte(|c| Ok(c.definir_boite(&url, Some(&annonce.adresse))?))?;
    Ok(true)
}
