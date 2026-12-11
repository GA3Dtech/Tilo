//! Position exacte, partagée seulement avec la famille proche, et seulement si on le veut.
//!
//! Par défaut, chacun n'est visible que par sa zone d'environ 5 km. Le partage de la
//! position exacte se règle par niveau du groupe Famille (1 = les plus proches) ; il
//! s'arrête dès qu'on le coupe : au prochain échange, la position disparaît chez eux.
//! Elle ne passe jamais par un relais communautaire.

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
    /// Met à jour ma position exacte (elle reste sur mes appareils sauf partage).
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

    /// Partager ma position exacte avec la famille jusqu'au niveau donné, ou arrêter (`None`).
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

    /// La position que je donne à ce demandeur : seulement un membre de ma famille au bon niveau.
    pub fn position_pour(&self, demandeur: &CleAuteur) -> Resultat<Option<Position>> {
        let (Some(niveau), Some(contact)) = (self.partage_position()?, self.contact(demandeur)?) else {
            return Ok(None);
        };
        if self.en_pause()? || contact.groupe != Some(Groupe::Famille) || contact.niveau > niveau {
            return Ok(None);
        }
        self.ma_position()
    }

    /// Enregistre (ou efface) la position que ce contact me partage.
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

    /// Les proches qui me partagent leur position exacte.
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
