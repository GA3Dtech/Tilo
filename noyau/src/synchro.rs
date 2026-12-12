//! Synchronisation protocol, independent of the transport.
//! The same code serves on mobile (via Iroh) and in the simulation (virtual network).
//!
//! 1. The requester proves its identity: it signs a message bound to the two devices.
//! 2. It gives the list of this author's posts that it already has.
//! 3. The author answers with a **signed manifest, specific to this requester**: the exact
//!    list of posts it is now allowed to see, plus the ones it is missing.
//!    Anything no longer listed disappears on its side: expired post, removed from the showcase,
//!    edited, suspended, profile paused, or requester restricted.
//! 4. In the same answer: the author's direct messages for the requester, and their exact
//!    position if they share it with them (family).

use std::collections::BTreeMap;

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::appareils::AppareilsSignes;
use crate::attestations::Attestations;
use crate::courrier::Courrier;
use crate::jury::{Contestation, Decision};
use crate::limites::PERSISTANCE_DEPART_MS;
use crate::{
    maintenant_ms, Bulletin, CleAuteur, Erreur, Manifeste, MessageDirect, Parrainage, Position, Post, Resultat,
};

/// Validity of an identity proof, to limit replay.
pub const PREUVE_VALIDITE_MS: u64 = 5 * 60 * 1000;
/// Maximum number of posts returned per response.
pub const POSTS_PAR_REPONSE: usize = crate::limites::SYNCHRO_POSTS_MAX;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Demande {
    pub demandeur: CleAuteur,
    pub horodatage: u64,
    pub preuve: Signature,
    /// Requested author.
    pub auteur: CleAuteur,
    /// Identifiers of this author's posts that the requester already has.
    pub connus: Vec<String>,
    /// Timestamp of the last direct message received from this author.
    pub messages_depuis: u64,
    /// Sealed envelopes the requester hands over (points-tilo.md §7): for the server's owner,
    /// or for one of its contacts (two-hop carriage). Bounded by `SYNCHRO_ENVELOPPES_MAX`.
    pub enveloppes: Vec<crate::Enveloppe>,
    /// Hash of the author's evidence bundle I hold (zero if none): resent only if it changed.
    pub attestations_connues: [u8; 32],
    /// Bundles I would like from the author's device: people around the author (2 hops),
    /// to see the graph a jury is drawn from (≤ `ATTESTATIONS_DEMANDEES_MAX`).
    pub attestations_de: Vec<CleAuteur>,
    /// Short ids of the jury decisions I already hold.
    pub decisions_connues: Vec<[u8; 8]>,
    /// Ids of this author's posts I refused for tier or quota reasons: not resent for a day.
    pub refuses: Vec<String>,
    /// Ids of the sealed envelopes I received recently: not resent.
    pub courrier_recu: Vec<[u8; 16]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum Reponse {
    Contenu {
        manifeste: Manifeste,
        posts: Vec<Post>,
        parrainages: Vec<Parrainage>,
        /// Direct messages from the author to the requester, since `messages_depuis`.
        messages: Vec<MessageDirect>,
        /// Exact position, only for the family the author shares it with.
        position: Option<Position>,
        /// Votation ballots: the requester's own votations' ballots I hold, and the
        /// ballots of my votations it can see.
        bulletins: Vec<Bulletin>,
        /// The author's signed device list (phone, personal node): where to reach them.
        appareils: Option<AppareilsSignes>,
        /// Signed results of the author's closed votations (list of the ballots counted).
        resultats: Vec<crate::publications::ResultatSigne>,
        /// The meeting signed by the author and the requester, if any: completes the
        /// requester's half after a two-scan meeting without network.
        rencontres: Vec<crate::Rencontre>,
        /// Sealed envelopes for the requester that the author carries or wrote.
        enveloppes: Vec<crate::Enveloppe>,
        /// The author's evidence bundle, if the requester's copy is outdated (P0-5).
        attestations: Option<Attestations>,
        /// Bundles of other people: root authors of relayed advanced publications, and the
        /// ones asked in `attestations_de`.
        attestations_tiers: Vec<Attestations>,
        /// Jury decisions about the author and the author's contacts (P1-1).
        decisions: Vec<Decision>,
        /// Signed contestations of those decisions by the authors concerned.
        contestations: Vec<Contestation>,
        /// Sealed envelopes whose next hop is the requester.
        courrier: Vec<Courrier>,
        /// Ids of the requester's posts the author refused for tier or quota reasons
        /// (feedback: "not accepted by N contacts").
        refus: Vec<String>,
    },
    Refus(String),
}

/// What is proven by signing: "I, the requester, am talking to this device, now".
pub fn message_preuve(contexte_serveur: &[u8], contexte_demandeur: &[u8], horodatage: u64) -> Vec<u8> {
    let contexte = crate::identite::contexte::PREUVE;
    let mut message = vec![contexte.len() as u8];
    message.extend_from_slice(contexte.as_bytes());
    for partie in [contexte_serveur, contexte_demandeur] {
        message.extend_from_slice(&(partie.len() as u32).to_be_bytes());
        message.extend_from_slice(partie);
    }
    message.extend_from_slice(&horodatage.to_be_bytes());
    message
}

/// Access level of a requester.
pub enum Acces {
    Refuse(&'static str),
    /// Restricted: it receives an empty manifest, as if nothing were published.
    Muet,
    Autorise,
}

/// Something that can answer on behalf of an author: their phone, their personal
/// node (same identity), or a relay that hosts them temporarily.
pub trait Source {
    fn proprietaire(&self) -> CleAuteur;
    fn acces(&self, demandeur: &CleAuteur) -> Resultat<Acces>;
    /// Signed manifest for this requester (empty if muted).
    fn manifeste_pour(&self, demandeur: &CleAuteur, muet: bool) -> Resultat<Manifeste>;
    fn post(&self, id: &str) -> Resultat<Option<Post>>;
    fn parrainages(&self) -> Resultat<Vec<Parrainage>>;
    /// Direct messages for this requester (none by default: a relay does not carry any).
    fn messages_pour(&self, _demandeur: &CleAuteur, _depuis: u64) -> Resultat<Vec<MessageDirect>> {
        Ok(vec![])
    }
    fn position_pour(&self, _demandeur: &CleAuteur) -> Resultat<Option<Position>> {
        Ok(None)
    }
    /// Votation ballots for this requester (none by default).
    fn bulletins_pour(&self, _demandeur: &CleAuteur) -> Resultat<Vec<Bulletin>> {
        Ok(vec![])
    }
    /// Signed votation results for this requester (none by default).
    fn resultats_pour(&self, _demandeur: &CleAuteur) -> Resultat<Vec<crate::publications::ResultatSigne>> {
        Ok(vec![])
    }
    /// Meetings signed by the owner and this requester (none by default).
    fn rencontres_pour(&self, _demandeur: &CleAuteur) -> Resultat<Vec<crate::Rencontre>> {
        Ok(vec![])
    }
    /// Sealed envelopes for this requester (none by default).
    fn enveloppes_pour(&self, _demandeur: &CleAuteur) -> Resultat<Vec<crate::Enveloppe>> {
        Ok(vec![])
    }
    /// The owner's signed device list (none by default).
    fn appareils(&self) -> Resultat<Option<AppareilsSignes>> {
        Ok(None)
    }
    /// The owner's evidence bundle (none by default: the owner may omit it, which only lowers
    /// their own tier).
    fn attestations(&self) -> Resultat<Option<Attestations>> {
        Ok(None)
    }
    /// Bundles held for other people: the roots of these posts, and the keys asked.
    fn attestations_tiers(&self, _posts: &[Post], _demandees: &[CleAuteur]) -> Resultat<Vec<Attestations>> {
        Ok(vec![])
    }
    /// Jury decisions (and contestations) the requester does not hold yet.
    fn decisions_pour(&self, _connues: &[[u8; 8]]) -> Resultat<(Vec<Decision>, Vec<Contestation>)> {
        Ok((vec![], vec![]))
    }
    /// Sealed envelopes whose next hop is the requester.
    fn courrier_pour(&self, _demandeur: &CleAuteur, _recus: &[[u8; 16]]) -> Resultat<Vec<Courrier>> {
        Ok(vec![])
    }
    /// The requester's posts I refused for tier or quota reasons.
    fn refus_pour(&self, _demandeur: &CleAuteur) -> Resultat<Vec<String>> {
        Ok(vec![])
    }
}

/// Answers a request, whatever the transport.
pub fn repondre(source: &dyn Source, demande: &Demande, contexte_serveur: &[u8], contexte_demandeur: &[u8]) -> Reponse {
    match repondre_ou_erreur(source, demande, contexte_serveur, contexte_demandeur) {
        Ok(reponse) => reponse,
        Err(e) => Reponse::Refus(e.to_string()),
    }
}

fn repondre_ou_erreur(
    source: &dyn Source,
    demande: &Demande,
    contexte_serveur: &[u8],
    contexte_demandeur: &[u8],
) -> Resultat<Reponse> {
    if maintenant_ms().abs_diff(demande.horodatage) > PREUVE_VALIDITE_MS {
        return Err(Erreur::Refus("preuve expirée".into()));
    }
    let message = message_preuve(contexte_serveur, contexte_demandeur, demande.horodatage);
    demande
        .demandeur
        .verifier(&message, &demande.preuve)
        .map_err(|_| Erreur::Refus("preuve d'identité invalide".into()))?;
    if demande.auteur != source.proprietaire() {
        return Err(Erreur::Refus("cet appareil ne sert pas cet auteur".into()));
    }
    let muet = match source.acces(&demande.demandeur)? {
        Acces::Refuse(raison) => return Err(Erreur::Refus(raison.into())),
        Acces::Muet => true,
        Acces::Autorise => false,
    };
    let manifeste = source.manifeste_pour(&demande.demandeur, muet)?;
    let mut posts = Vec::new();
    for id in manifeste.ids() {
        if posts.len() >= POSTS_PAR_REPONSE {
            break;
        }
        if !demande.connus.contains(&id) && !demande.refuses.contains(&id) {
            if let Some(post) = source.post(&id)? {
                posts.push(post);
            }
        }
    }
    let parrainages = if muet { vec![] } else { source.parrainages()? };
    let (messages, position, bulletins) = if muet {
        (vec![], None, vec![])
    } else {
        (
            source.messages_pour(&demande.demandeur, demande.messages_depuis)?,
            source.position_pour(&demande.demandeur)?,
            source.bulletins_pour(&demande.demandeur)?,
        )
    };
    // Decisions travel even to a muted requester: a decision must not be silenced.
    let (decisions, contestations) = source.decisions_pour(&demande.decisions_connues)?;
    Ok(Reponse::Contenu {
        manifeste,
        parrainages,
        messages,
        position,
        bulletins,
        appareils: if muet { None } else { source.appareils()? },
        resultats: if muet { vec![] } else { source.resultats_pour(&demande.demandeur)? },
        rencontres: if muet { vec![] } else { source.rencontres_pour(&demande.demandeur)? },
        enveloppes: if muet { vec![] } else { source.enveloppes_pour(&demande.demandeur)? },
        attestations: if muet {
            None
        } else {
            source
                .attestations()?
                .filter(|a| a.empreinte() != demande.attestations_connues)
        },
        attestations_tiers: if muet {
            vec![]
        } else {
            let demandees: Vec<CleAuteur> = demande
                .attestations_de
                .iter()
                .take(crate::limites::ATTESTATIONS_DEMANDEES_MAX)
                .copied()
                .collect();
            source.attestations_tiers(&posts, &demandees)?
        },
        decisions,
        contestations,
        courrier: source.courrier_pour(&demande.demandeur, &demande.courrier_recu)?,
        refus: source.refus_pour(&demande.demandeur)?,
        posts,
    })
}

/// Working copy entrusted to a community relay: the "temporary persistence"
/// (temporary hosting, `hébergement temporaire`) offered to new members. It expires by itself.
/// Since the relay does not have the author's key, the author entrusts it with manifests
/// that are already signed, one per contact.
/// Prototype: signed posts in plain text; the real app will encrypt them so the relay reads nothing.
#[derive(Clone, Debug)]
pub struct Hebergement {
    pub proprietaire: CleAuteur,
    pub nom: String,
    pub manifestes: BTreeMap<CleAuteur, Manifeste>,
    pub posts: Vec<Post>,
    pub parrainages: Vec<Parrainage>,
    pub expire_le: u64,
}

impl Hebergement {
    pub fn duree_depart() -> u64 {
        PERSISTANCE_DEPART_MS
    }

    pub fn actif(&self) -> bool {
        maintenant_ms() < self.expire_le
    }

    pub fn poids(&self) -> usize {
        self.posts.iter().map(|p| p.poids()).sum()
    }
}

impl Source for Hebergement {
    fn proprietaire(&self) -> CleAuteur {
        self.proprietaire
    }

    fn acces(&self, demandeur: &CleAuteur) -> Resultat<Acces> {
        if !self.actif() {
            return Ok(Acces::Refuse("hébergement expiré"));
        }
        if !self.manifestes.contains_key(demandeur) {
            return Ok(Acces::Refuse("vous n'êtes pas dans ses contacts"));
        }
        Ok(Acces::Autorise)
    }

    fn manifeste_pour(&self, demandeur: &CleAuteur, _muet: bool) -> Resultat<Manifeste> {
        // The entrusted manifests already take the author's restrictions into account.
        self.manifestes
            .get(demandeur)
            .cloned()
            .ok_or_else(|| Erreur::Refus("aucun manifeste".into()))
    }

    fn post(&self, id: &str) -> Resultat<Option<Post>> {
        Ok(self.posts.iter().find(|p| p.id() == id).cloned())
    }

    fn parrainages(&self) -> Resultat<Vec<Parrainage>> {
        Ok(self.parrainages.clone())
    }
}
