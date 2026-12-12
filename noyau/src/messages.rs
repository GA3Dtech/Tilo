//! Direct messages between two contacts.
//!
//! A message is signed by its author and stays with them until the
//! recipient comes to fetch it, during the usual synchronisation: it only
//! goes through the two devices (and their personal nodes), never through a community
//! relay. The Iroh transport is end-to-end encrypted between the two devices.
//! Prototype: messages are stored in plain text on the devices (like posts).

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::depot::Liste;
use crate::{maintenant_ms, CleAuteur, Compte, Contact, Erreur, Resultat};

/// Maximum length of a direct message.
pub const MESSAGE_MAX_CARACTERES: usize = 1000;
/// Messages kept per conversation (the oldest are erased).
pub const MESSAGES_PAR_CONVERSATION: usize = 300;

const PREFIXE: &str = "dm:";
const PREFIXE_LU: &str = "dm_lu:";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuMessage {
    pub de: CleAuteur,
    pub a: CleAuteur,
    pub horodatage: u64,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MessageDirect {
    pub contenu: ContenuMessage,
    pub signature: Signature,
}

impl MessageDirect {
    pub fn verifier(&self) -> Resultat<()> {
        let n = self.contenu.texte.chars().count();
        if n == 0 || n > MESSAGE_MAX_CARACTERES {
            return Err(Erreur::Refus("message vide ou trop long".into()));
        }
        self.contenu
            .de
            .verifier_avec_contexte(crate::identite::contexte::MESSAGE, &self.contenu, &self.signature)
    }

    pub fn id(&self) -> String {
        blake3::hash(&postcard::to_stdvec(self).unwrap_or_default()).to_hex()[..24].to_string()
    }
}

/// A conversation, for the message list.
#[derive(Clone, Debug)]
pub struct Conversation {
    pub contact: Contact,
    pub dernier: Option<MessageDirect>,
    pub non_lus: usize,
}

fn cle_conversation(avec: &CleAuteur) -> String {
    format!("{PREFIXE}{}", avec.hex())
}

impl Compte {
    /// All the messages exchanged with this contact, oldest to newest.
    pub fn conversation(&self, avec: &CleAuteur) -> Resultat<Vec<MessageDirect>> {
        Ok(self
            .depot
            .reglage(&cle_conversation(avec))?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    fn enregistrer_conversation(&mut self, avec: &CleAuteur, mut messages: Vec<MessageDirect>) -> Resultat<()> {
        messages.sort_by_key(|m| m.contenu.horodatage);
        let surplus = messages.len().saturating_sub(MESSAGES_PAR_CONVERSATION);
        messages.drain(..surplus);
        self.depot
            .definir_reglage(&cle_conversation(avec), Some(&postcard::to_stdvec(&messages)?))
    }

    /// Writes to a contact. The message goes out the next time they connect.
    pub fn envoyer_message(&mut self, a: &CleAuteur, texte: &str) -> Resultat<MessageDirect> {
        self.verifier_pas_bloque()?;
        if !self.est_contact(a)? {
            return Err(Erreur::Refus("on n'écrit qu'à ses contacts".into()));
        }
        let contenu = ContenuMessage {
            de: self.cle(),
            a: *a,
            horodatage: maintenant_ms(),
            texte: texte.trim().to_string(),
        };
        let signature = self.identite.signer_avec_contexte(crate::identite::contexte::MESSAGE, &contenu)?;
        let message = MessageDirect { contenu, signature };
        message.verifier()?;
        let mut fil = self.conversation(a)?;
        fil.push(message.clone());
        self.enregistrer_conversation(a, fil)?;
        self.gagner(crate::score::Action::Message)?;
        Ok(message)
    }

    /// What I wrote to this requester after `depuis` (served during synchronisation).
    /// Nothing for a restricted person.
    pub fn messages_pour(&self, demandeur: &CleAuteur, depuis: u64) -> Resultat<Vec<MessageDirect>> {
        if self.depot.liste(Liste::Restreints)?.contains(demandeur) {
            return Ok(vec![]);
        }
        Ok(self
            .conversation(demandeur)?
            .into_iter()
            .filter(|m| m.contenu.de == self.cle() && m.contenu.horodatage > depuis)
            .collect())
    }

    /// Timestamp of the last message received from this author (to request only what follows).
    pub fn dernier_message_de(&self, auteur: &CleAuteur) -> Resultat<u64> {
        Ok(self
            .conversation(auteur)?
            .iter()
            .filter(|m| m.contenu.de == *auteur)
            .map(|m| m.contenu.horodatage)
            .max()
            .unwrap_or(0))
    }

    /// Files the messages received from `auteur`. Returns the number of new ones.
    pub(crate) fn recevoir_messages(&mut self, auteur: &CleAuteur, messages: Vec<MessageDirect>) -> Resultat<usize> {
        if messages.is_empty() {
            return Ok(0);
        }
        let mut fil = self.conversation(auteur)?;
        let mut nouveaux = 0;
        for m in messages {
            if m.contenu.de != *auteur || m.contenu.a != self.cle() || m.verifier().is_err() {
                continue;
            }
            if !fil.iter().any(|x| x.signature == m.signature) {
                fil.push(m);
                nouveaux += 1;
            }
        }
        if nouveaux > 0 {
            self.enregistrer_conversation(auteur, fil)?;
        }
        Ok(nouveaux)
    }

    pub fn marquer_lu(&mut self, avec: &CleAuteur) -> Resultat<()> {
        let maintenant = postcard::to_stdvec(&maintenant_ms())?;
        self.depot
            .definir_reglage(&format!("{PREFIXE_LU}{}", avec.hex()), Some(&maintenant))
    }

    pub fn non_lus(&self, avec: &CleAuteur) -> Resultat<usize> {
        let lu: u64 = self
            .depot
            .reglage(&format!("{PREFIXE_LU}{}", avec.hex()))?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or(0);
        Ok(self
            .conversation(avec)?
            .iter()
            .filter(|m| m.contenu.de == *avec && m.contenu.horodatage > lu)
            .count())
    }

    /// My conversations, most recent first (contacts without messages at the end).
    pub fn conversations(&self) -> Resultat<Vec<Conversation>> {
        let mut liste = Vec::new();
        for contact in self.contacts()? {
            let fil = self.conversation(&contact.cle)?;
            liste.push(Conversation {
                non_lus: self.non_lus(&contact.cle)?,
                dernier: fil.last().cloned(),
                contact,
            });
        }
        liste.sort_by_key(|c| std::cmp::Reverse(c.dernier.as_ref().map(|m| m.contenu.horodatage).unwrap_or(0)));
        Ok(liste)
    }
}
