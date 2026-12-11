//! Exact position, shared only with close family, and only if you want to.
//!
//! By default, everyone is visible only through their zone of about 5 km. Sharing the
//! exact position is set by level of the Family group (1 = the closest); it
//! stops as soon as you turn it off: at the next exchange, the position disappears on their side.
//! It never goes through a community relay.

use serde::{Deserialize, Serialize};

use crate::{maintenant_ms, CleAuteur, Compte, Contact, Erreur, Groupe, Resultat};

const REGLAGE_POSITION: &str = "position_exacte";
const REGLAGE_PARTAGE: &str = "position_partage_famille";
const PREFIXE_RECUE: &str = "position_de:";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub lat: f64,
    pub lon: f64,
    pub horodatage: u64,
}

impl Compte {
    /// Updates my exact position (it stays on my devices unless shared).
    pub fn definir_position(&mut self, lat: f64, lon: f64) -> Resultat<()> {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err(Erreur::CoordonneesInvalides);
        }
        let p = Position {
            lat,
            lon,
            horodatage: maintenant_ms(),
        };
        self.depot
            .definir_reglage(REGLAGE_POSITION, Some(&postcard::to_stdvec(&p)?))
    }

    pub fn ma_position(&self) -> Resultat<Option<Position>> {
        Ok(self
            .depot
            .reglage(REGLAGE_POSITION)?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// Shares my exact position with family up to the given level, or stops (`None`).
    pub fn partager_position(&mut self, niveau_famille: Option<u8>) -> Resultat<()> {
        match niveau_famille {
            Some(n) if (1..=crate::limites::NIVEAUX).contains(&n) => {
                self.depot.definir_reglage(REGLAGE_PARTAGE, Some(&[n]))
            }
            Some(_) => Err(Erreur::Refus("niveau entre 1 et 3".into())),
            None => self.depot.definir_reglage(REGLAGE_PARTAGE, None),
        }
    }

    pub fn partage_position(&self) -> Resultat<Option<u8>> {
        Ok(self.depot.reglage(REGLAGE_PARTAGE)?.and_then(|b| b.first().copied()))
    }

    /// The position I give to this requester: only a family member at the right level.
    pub fn position_pour(&self, demandeur: &CleAuteur) -> Resultat<Option<Position>> {
        let (Some(niveau), Some(contact)) = (self.partage_position()?, self.contact(demandeur)?) else {
            return Ok(None);
        };
        if self.en_pause()? || contact.groupe != Some(Groupe::Famille) || contact.niveau > niveau {
            return Ok(None);
        }
        self.ma_position()
    }

    /// Stores (or clears) the position this contact shares with me.
    pub(crate) fn recevoir_position(&mut self, de: &CleAuteur, position: Option<Position>) -> Resultat<()> {
        let cle = format!("{PREFIXE_RECUE}{}", de.hex());
        match position {
            Some(p) => self.depot.definir_reglage(&cle, Some(&postcard::to_stdvec(&p)?)),
            None => self.depot.definir_reglage(&cle, None),
        }
    }

    pub fn position_de(&self, cle: &CleAuteur) -> Resultat<Option<Position>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_RECUE}{}", cle.hex()))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// The close ones who share their exact position with me.
    pub fn positions_famille(&self) -> Resultat<Vec<(Contact, Position)>> {
        let mut liste = Vec::new();
        for c in self.contacts()? {
            if let Some(p) = self.position_de(&c.cle)? {
                liste.push((c, p));
            }
        }
        Ok(liste)
    }
}
