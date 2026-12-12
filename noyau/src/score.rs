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

use crate::points::TypePoint;
use crate::{maintenant_ms, Compte, Erreur, GenreAvance, Resultat};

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
    /// Vouching for a person you have met (outside the daily cap, but capped per period:
    /// see `gagner_parrainage`).
    Parrainer,
    /// Being sponsored by someone you have met (same).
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

/// Direction of a sponsorship, for the per-period cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensParrainage {
    Donne,
    Recu,
}

/// When counted sponsorships happened (kept apart from `Score` so its stored format is unchanged).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct HistoriqueParrainages {
    donnes: Vec<u64>,
    recus: Vec<u64>,
}

const REGLAGE_PARRAINAGES: &str = "score_parrainages";

/// Points of a sponsorship in a ring where `partages` sponsors are already shared.
pub fn rendement_parrainage(base: i64, partages: usize) -> i64 {
    base / (1 + partages as i64)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sanction {
    pub horodatage: u64,
    pub motif: String,
    pub points: i64,
}

/// Score tiers, from the lowest. Every extra capacity in Tilo is tied to a tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Palier {
    /// Negative score: on probation.
    Sursis,
    /// 0–19 points: sprout.
    Pousse,
    /// 20–99 points: young linden.
    JeuneTilleul,
    /// 100–299 points: linden.
    Tilleul,
    /// 300 points and more: great linden.
    GrandTilleul,
}

impl Palier {
    pub const TOUS: [Palier; 5] = [
        Palier::Sursis,
        Palier::Pousse,
        Palier::JeuneTilleul,
        Palier::Tilleul,
        Palier::GrandTilleul,
    ];

    /// French name (reference language).
    pub fn nom(self) -> &'static str {
        match self {
            Palier::Sursis => "En sursis",
            Palier::Pousse => "Pousse",
            Palier::JeuneTilleul => "Jeune tilleul",
            Palier::Tilleul => "Tilleul",
            Palier::GrandTilleul => "Grand tilleul",
        }
    }

    /// Lowest score of the tier.
    pub fn seuil(self) -> i64 {
        match self {
            Palier::Sursis => i64::MIN,
            Palier::Pousse => 0,
            Palier::JeuneTilleul => 20,
            Palier::Tilleul => 100,
            Palier::GrandTilleul => 300,
        }
    }

    pub fn capacite_vitrine(self) -> usize {
        match self {
            Palier::Sursis => 3,
            Palier::Pousse => 6,
            Palier::JeuneTilleul => 12,
            Palier::Tilleul => 18,
            Palier::GrandTilleul => crate::limites::VITRINE_MAX,
        }
    }

    /// How many publications of this advanced kind per rolling week (0 = not unlocked).
    pub fn quota_hebdo(self, genre: GenreAvance) -> usize {
        use GenreAvance::*;
        use Palier::*;
        match (self, genre) {
            (JeuneTilleul, Discussion) => 2,
            (Tilleul, Discussion) => 4,
            (GrandTilleul, Discussion) => 6,
            (Tilleul, Article) | (Tilleul, Votation) => 1,
            (GrandTilleul, Article) | (GrandTilleul, Votation) => 2,
            _ => 0,
        }
    }

    /// Votations that may be open at the same time.
    pub fn votations_ouvertes_max(self) -> usize {
        match self {
            Palier::Tilleul => 1,
            Palier::GrandTilleul => 2,
            _ => 0,
        }
    }

    /// Tilo points of this kind allowed per rolling week (0 = not unlocked yet). A renewal
    /// counts as one more. See `docs/design/points-tilo.md` §11.
    pub fn quota_points_hebdo(self, genre: TypePoint) -> usize {
        use Palier::*;
        use TypePoint::*;
        match (self, genre) {
            (Sursis, _) => 0,
            (Pousse, Annonce) => 3,
            (JeuneTilleul, Annonce) => 5,
            (Tilleul, Annonce) => 8,
            (GrandTilleul, Annonce) => 12,
            (_, Recherche) => crate::limites::RECHERCHES_SEMAINE,
            (JeuneTilleul, Vitrine) | (JeuneTilleul, Lieu) => 1,
            (Tilleul, Vitrine) | (Tilleul, Lieu) => 2,
            (GrandTilleul, Vitrine) | (GrandTilleul, Lieu) => 3,
            (Tilleul, Question) | (Tilleul, Article) => 1,
            (GrandTilleul, Question) | (GrandTilleul, Article) => 2,
            _ => 0,
        }
    }

    /// Points that may be live at the same time.
    pub fn points_actifs_max(self) -> usize {
        match self {
            Palier::Sursis => 0,
            Palier::Pousse => 3,
            Palier::JeuneTilleul => 6,
            Palier::Tilleul => 12,
            Palier::GrandTilleul => 20,
        }
    }

    /// First tier that unlocks this kind of point.
    pub fn deverrouille_point(genre: TypePoint) -> Palier {
        Palier::TOUS
            .into_iter()
            .find(|p| p.quota_points_hebdo(genre) > 0)
            .unwrap_or(Palier::GrandTilleul)
    }

    /// First tier that unlocks this advanced kind.
    pub fn deverrouille(genre: GenreAvance) -> Palier {
        Palier::TOUS
            .into_iter()
            .find(|p| p.quota_hebdo(genre) > 0)
            .unwrap_or(Palier::GrandTilleul)
    }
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

    /// The tier, which decides what the person may do (*you can do more when you do well*).
    pub fn niveau(&self) -> Palier {
        match self.points {
            p if p < 0 => Palier::Sursis,
            0..=19 => Palier::Pousse,
            20..=99 => Palier::JeuneTilleul,
            100..=299 => Palier::Tilleul,
            _ => Palier::GrandTilleul,
        }
    }

    /// Name of the rank, for the profile (French; the interfaces translate `niveau()`).
    pub fn palier(&self) -> &'static str {
        self.niveau().nom()
    }

    /// How many posts can be kept in the showcase, depending on the rank.
    pub fn capacite_vitrine(&self) -> usize {
        self.niveau().capacite_vitrine()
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

    pub(crate) fn enregistrer_score(&mut self, s: &Score) -> Resultat<()> {
        self.depot.definir_reglage(REGLAGE, Some(&postcard::to_stdvec(s)?))
    }

    /// Points for a sponsorship given or received (security brief P0-2):
    /// - at most `PARRAINAGES_COMPTES_PAR_PERIODE` counted per direction and per period;
    /// - diminishing returns in a dense ring: the base is divided by `1 + partages`, where
    ///   `partages` counts the sponsors already shared with the other person (+1 if reciprocal).
    ///
    /// Returns the points earned.
    pub(crate) fn gagner_parrainage(&mut self, sens: SensParrainage, partages: usize) -> Resultat<i64> {
        use crate::limites::{PARRAINAGES_COMPTES_PAR_PERIODE, PERIODE_PARRAINAGE_MS};
        let maintenant = maintenant_ms();
        let mut h: HistoriqueParrainages = self
            .depot
            .reglage(REGLAGE_PARRAINAGES)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default();
        let (liste, action) = match sens {
            SensParrainage::Donne => (&mut h.donnes, Action::Parrainer),
            SensParrainage::Recu => (&mut h.recus, Action::EtreParraine),
        };
        liste.retain(|t| maintenant.saturating_sub(*t) < PERIODE_PARRAINAGE_MS);
        if liste.len() >= PARRAINAGES_COMPTES_PAR_PERIODE {
            return Ok(0);
        }
        liste.push(maintenant);
        self.depot
            .definir_reglage(REGLAGE_PARRAINAGES, Some(&postcard::to_stdvec(&h)?))?;
        let gain = rendement_parrainage(action.points().0, partages);
        let mut s = self.score()?;
        s.points += gain;
        self.enregistrer_score(&s)?;
        Ok(gain)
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

    /// Simulation and demo only: sets the score directly, to start from a world where
    /// people already have a history. Never call this from a real app.
    #[doc(hidden)]
    pub fn regler_points_simulation(&mut self, points: i64) -> Resultat<()> {
        let mut s = self.score()?;
        s.points = points;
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
