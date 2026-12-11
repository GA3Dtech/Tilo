//! Experience score: it rises with activity, drops with posts removed
//! after a report, and a score that is too negative temporarily blocks the account.
//!
//! So as not to push people to post for the sake of posting, activity earns at most
//! `PLAFOND_JOUR` points per day: regularity matters more than volume.
//! After a block, the score restarts from zero; the sanction stays in the history.
//!
//! What the score brings: room in the showcase (`vitrine`) (and in the shop behind it).
//! What losing it costs: with a negative score, you can no longer sponsor, and
//! sponsors also lose points when the person they sponsored is sanctioned
//! (cascading responsibility, applied by the caller).
//!
//! Prototype: the score is computed on the person's device. In the real app,
//! sanctions will be decisions signed by the sponsors, which other
//! devices verify themselves before accepting the person's posts.

use serde::{Deserialize, Serialize};

use crate::{maintenant_ms, Compte, Erreur, Resultat};

const REGLAGE: &str = "score";
const JOUR_MS: u64 = 24 * 3600 * 1000;

/// Maximum activity points earned per day.
pub const PLAFOND_JOUR: i64 = 10;
/// Below this, the account is blocked.
pub const SEUIL_BLOCAGE: i64 = -30;
/// Duration of a block.
pub const DUREE_BLOCAGE_MS: u64 = 7 * JOUR_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Publier,
    Relayer,
    Message,
    /// Vouching for a person you have met (outside the cap).
    Parrainer,
    /// Being sponsored (outside the cap).
    EtreParraine,
}

impl Action {
    fn points(self) -> (i64, bool) {
        match self {
            Action::Publier => (3, true),
            Action::Relayer => (1, true),
            Action::Message => (1, true),
            Action::Parrainer => (10, false),
            Action::EtreParraine => (5, false),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sanction {
    pub horodatage: u64,
    pub motif: String,
    pub points: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub points: i64,
    jour: u64,
    points_du_jour: i64,
    pub sanctions: Vec<Sanction>,
    pub bloque_jusqu_a: u64,
}

impl Score {
    pub fn bloque(&self) -> bool {
        maintenant_ms() < self.bloque_jusqu_a
    }

    /// Name of the rank, for the profile.
    pub fn palier(&self) -> &'static str {
        match self.points {
            p if p < 0 => "En sursis",
            0..=19 => "Pousse",
            20..=99 => "Jeune tilleul",
            100..=299 => "Tilleul",
            _ => "Grand tilleul",
        }
    }

    /// How many posts can be kept in the showcase, depending on the rank.
    pub fn capacite_vitrine(&self) -> usize {
        match self.points {
            p if p < 0 => 3,
            0..=19 => 6,
            20..=99 => 12,
            100..=299 => 18,
            _ => crate::limites::VITRINE_MAX,
        }
    }

    /// End of a past block: restart from zero.
    fn normaliser(&mut self) {
        if self.bloque_jusqu_a > 0 && !self.bloque() && self.points < 0 {
            self.points = 0;
            self.bloque_jusqu_a = 0;
        }
    }
}

impl Compte {
    pub fn score(&self) -> Resultat<Score> {
        let mut s: Score = self
            .depot
            .reglage(REGLAGE)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default();
        s.normaliser();
        Ok(s)
    }

    fn enregistrer_score(&mut self, s: &Score) -> Resultat<()> {
        self.depot.definir_reglage(REGLAGE, Some(&postcard::to_stdvec(s)?))
    }

    pub(crate) fn gagner(&mut self, action: Action) -> Resultat<()> {
        let mut s = self.score()?;
        let (points, plafonne) = action.points();
        if plafonne {
            let jour = maintenant_ms() / JOUR_MS;
            if s.jour != jour {
                s.jour = jour;
                s.points_du_jour = 0;
            }
            let gain = points.min(PLAFOND_JOUR - s.points_du_jour).max(0);
            s.points_du_jour += gain;
            s.points += gain;
        } else {
            s.points += points;
        }
        self.enregistrer_score(&s)
    }

    /// Applies a sanction decided by the sponsors (post removed, edit required).
    pub fn sanctionner(&mut self, motif: &str, points: i64) -> Resultat<Score> {
        let mut s = self.score()?;
        let points = -points.abs();
        s.points += points;
        s.sanctions.push(Sanction {
            horodatage: maintenant_ms(),
            motif: motif.to_string(),
            points,
        });
        if s.points < SEUIL_BLOCAGE && !s.bloque() {
            s.bloque_jusqu_a = maintenant_ms() + DUREE_BLOCAGE_MS;
        }
        self.enregistrer_score(&s)?;
        Ok(s)
    }

    pub(crate) fn verifier_pas_bloque(&self) -> Resultat<()> {
        let s = self.score()?;
        if s.bloque() {
            let jours = (s.bloque_jusqu_a - maintenant_ms()).div_ceil(JOUR_MS);
            return Err(Erreur::Refus(format!(
                "compte bloqué encore {jours} jour{} après des posts retirés par vos parrains",
                if jours > 1 { "s" } else { "" }
            )));
        }
        Ok(())
    }
}
