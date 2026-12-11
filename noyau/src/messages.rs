//! Messages directs entre deux contacts.
//!
//! Un message est signé par son auteur et reste chez lui jusqu'à ce que le
//! destinataire vienne le chercher, pendant la synchronisation habituelle : il ne
//! passe que par les deux appareils (et leurs nœuds perso), jamais par un relais
//! communautaire. Le transport Iroh est chiffré de bout en bout entre les deux appareils.
//! Prototype : les messages sont stockés en clair sur les appareils (comme les posts).

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::depot::Liste;
use crate::{maintenant_ms, CleAuteur, Compte, Contact, Erreur, Resultat};

/// Longueur maximale d'un message direct.
pub const MESSAGE_MAX_CARACTERES: usize = 1000;
/// Messages gardés par conversation (les plus anciens s'effacent).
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
            .verifier(&postcard::to_stdvec(&self.contenu)?, &self.signature)
    }

    pub fn id(&self) -> String {
        blake3::hash(&postcard::to_stdvec(self).unwrap_or_default()).to_hex()[..24].to_string()
    }
}

/// Une conversation, pour la liste des messages.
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
    /// Tous les messages échangés avec ce contact, du plus ancien au plus récent.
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

    /// Écrit à un contact. Le message part à son prochain passage.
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
        let signature = self.identite.signer(&postcard::to_stdvec(&contenu)?);
        let message = MessageDirect { contenu, signature };
        message.verifier()?;
        let mut fil = self.conversation(a)?;
        fil.push(message.clone());
        self.enregistrer_conversation(a, fil)?;
        self.gagner(crate::score::Action::Message)?;
        Ok(message)
    }

    /// Ce que j'ai écrit à ce demandeur après `depuis` (servi pendant la synchronisation).
    /// Rien pour une personne restreinte.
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

    /// Horodatage du dernier message reçu de cet auteur (pour ne demander que la suite).
    pub fn dernier_message_de(&self, auteur: &CleAuteur) -> Resultat<u64> {
        Ok(self
            .conversation(auteur)?
            .iter()
            .filter(|m| m.contenu.de == *auteur)
            .map(|m| m.contenu.horodatage)
            .max()
            .unwrap_or(0))
    }

    /// Range les messages reçus de `auteur`. Renvoie le nombre de nouveaux.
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

    /// Mes conversations, la plus récente d'abord (les contacts sans message à la fin).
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
