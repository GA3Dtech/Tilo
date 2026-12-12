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
    /// A share lasts `PARTAGE_POSITION_DUREE_MS` (30 days), then stops by itself until I
    /// confirm it again. Stopping is silent: the others simply stop receiving it, nothing
    /// tells them I stopped.
    pub fn partager_position(&mut self, niveau_famille: Option<u8>) -> Resultat<()> {
        match niveau_famille {
            Some(n) if (1..=crate::limites::NIVEAUX).contains(&n) => {
                let mut valeur = vec![n];
                valeur.extend_from_slice(&crate::maintenant_ms().to_le_bytes());
                self.depot.definir_reglage(REGLAGE_PARTAGE, Some(&valeur))
            }
            Some(_) => Err(Erreur::Refus("niveau entre 1 et 3".into())),
            None => self.depot.definir_reglage(REGLAGE_PARTAGE, None),
        }
    }

    /// The family level I share my exact position with, while the share is still valid.
    pub fn partage_position(&self) -> Resultat<Option<u8>> {
        Ok(match self.partage_position_expire_le()? {
            Some((n, fin)) if crate::maintenant_ms() < fin => Some(n),
            _ => None,
        })
    }

    /// The level and when the share ends (milliseconds), even if it has already ended.
    /// A share stored by an older version (no start date) counts as expired.
    pub fn partage_position_expire_le(&self) -> Resultat<Option<(u8, u64)>> {
        let Some(b) = self.depot.reglage(REGLAGE_PARTAGE)? else {
            return Ok(None);
        };
        let Some((&n, reste)) = b.split_first() else {
            return Ok(None);
        };
        let debut = reste.try_into().map(u64::from_le_bytes).unwrap_or(0);
        Ok(Some((n, debut + crate::limites::PARTAGE_POSITION_DUREE_MS)))
    }

    /// Who sees my exact position right now (to show in the settings).
    pub fn qui_voit_ma_position(&self) -> Resultat<Vec<Contact>> {
        let Some(niveau) = self.partage_position()? else {
            return Ok(vec![]);
        };
        if self.en_pause()? || self.ma_position()?.is_none() {
            return Ok(vec![]);
        }
        Ok(self
            .contacts()?
            .into_iter()
            .filter(|c| c.groupe == Some(Groupe::Famille) && c.niveau <= niveau)
            .collect())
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

#[cfg(test)]
mod tests {
    use crate::depot::StockageMemoire;
    use crate::limites::PARTAGE_POSITION_DUREE_MS;
    use crate::{regler_heure_simulee, Compte, Groupe};

    /// Security brief P1-6: an exact-position share expires and lists who sees it.
    #[test]
    fn partage_de_position_expire_et_se_voit() {
        let debut = 1_900_000_000_000;
        regler_heure_simulee(Some(debut));
        let compte = |n: &str| Compte::creer(Box::new(StockageMemoire::nouveau()), n, 46.5, 6.6).unwrap();
        let (mut alice, mut hugo) = (compte("Alice"), compte("Hugo"));
        let (ia, ih) = (alice.invitation_brute(None).unwrap(), hugo.invitation_brute(None).unwrap());
        alice.ajouter_invitation(&ih).unwrap();
        hugo.ajouter_invitation(&ia).unwrap();
        alice.classer(&hugo.cle(), Some(Groupe::Famille), 1).unwrap();
        alice.definir_position(46.51, 6.63).unwrap();
        alice.partager_position(Some(1)).unwrap();
        assert_eq!(alice.qui_voit_ma_position().unwrap().len(), 1);
        assert!(alice.position_pour(&hugo.cle()).unwrap().is_some());
        regler_heure_simulee(Some(debut + PARTAGE_POSITION_DUREE_MS + 1));
        assert!(alice.position_pour(&hugo.cle()).unwrap().is_none(), "expired");
        assert!(alice.qui_voit_ma_position().unwrap().is_empty());
        assert!(alice.partage_position_expire_le().unwrap().is_some(), "the app can offer to renew");
        regler_heure_simulee(None);
    }
}
