//! What a receiver refuses before keeping a post, beyond signatures and manifests.
//!
//! - A post removed by a jury, or waiting for the edit a jury required, is not taken back
//!   (P1-1), even if the author's manifest still lists it.

use crate::compte::Controle;
use crate::{Compte, Post, Resultat};

impl Compte {
    /// Decides whether a received (and already verified) post may be kept.
    pub(crate) fn controler_post(&self, post: &Post) -> Resultat<Controle> {
        let racine = post.racine();
        if self
            .depot
            .reglage(&format!("masque_jury:{}", racine.id()))?
            .is_some()
        {
            return Ok(Controle::Refuse);
        }
        Ok(Controle::Accepte)
    }
}
