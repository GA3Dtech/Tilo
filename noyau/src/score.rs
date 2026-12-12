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

    /// The tier of a number of points.
    pub fn de_points(points: i64) -> Palier {
        match points {
            p if p < 0 => Palier::Sursis,
            0..=19 => Palier::Pousse,
            20..=99 => Palier::JeuneTilleul,
            100..=299 => Palier::Tilleul,
            _ => Palier::GrandTilleul,
        }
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
        Palier::de_points(self.points)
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

// --- Observed score (security brief P0-5) ---
//
// The local score above is for the person's own screen. What others grant them is the
// *observed* score: computed by each receiver from signed evidence it holds (`attestations.rs`)
// and from jury decisions (`jury.rs`). "Anchored" evidence involves the receiver itself or one
// of its contacts met in person: a ring of keys that only met each other weighs little.

/// Points of the observed score (see `docs/design/score-verifiable.md`).
pub const POINTS_RENCONTRE_ANCREE: i64 = 6;
pub const PLAFOND_RENCONTRES_ANCREES: i64 = 60;
pub const POINTS_RENCONTRE_NON_ANCREE: i64 = 2;
pub const PLAFOND_RENCONTRES_NON_ANCREES: i64 = 20;
pub const POINTS_PARRAINAGE_ANCRE: i64 = 10;
pub const POINTS_PARRAINAGE_NON_ANCRE: i64 = 3;
pub const PLAFOND_PARRAINAGES_NON_ANCRES: i64 = 9;
pub const POINTS_ANCIENNETE_SEMAINE: i64 = 1;
pub const PLAFOND_ANCIENNETE: i64 = 52;
pub const POINTS_ACTIVITE_JOUR: i64 = 2;
pub const PLAFOND_ACTIVITE: i64 = 40;
/// Sanctions of a jury decision (unchanged from the sponsors' vote): post removed, edit
/// required, and for each sponsor of an author whose post was removed.
pub const SANCTION_RETRAIT: i64 = 25;
pub const SANCTION_MODIFICATION: i64 = 10;
pub const SANCTION_PARRAIN: i64 = 5;
const SEMAINE_MS: u64 = 7 * JOUR_MS;

/// What a receiver knows about an author, already verified.
#[derive(Clone, Debug, Default)]
pub struct PreuvesScore {
    pub maintenant: u64,
    /// The other person of each meeting of the author, its date, and whether it is anchored.
    pub rencontres: Vec<(crate::CleAuteur, u64, bool)>,
    /// Sponsorships received: sponsor, signed date, anchored, and how dense the ring is
    /// (`partages`, as in `rendement_parrainage`).
    pub parrainages: Vec<(crate::CleAuteur, u64, bool, usize)>,
    /// Days on which the receiver saw a fresh post from the author (last 90).
    pub jours_actifs: usize,
    /// Penalties from valid jury decisions: date, points (negative).
    pub sanctions: Vec<(u64, i64)>,
    /// Simulation and demo only: history older than the simulated world.
    pub historique: i64,
}

/// The score an author has *in my eyes*.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScoreObserve {
    pub points: i64,
    pub rencontres_ancrees: i64,
    pub rencontres_non_ancrees: i64,
    pub parrainages: i64,
    pub anciennete: i64,
    pub activite: i64,
    pub sanctions: i64,
    /// Simulation and demo only (`regler_historique_simulation`).
    pub historique: i64,
    /// Observed block: every post of the author signed in `[debut, fin)` is refused.
    pub blocage: Option<(u64, u64)>,
}

impl ScoreObserve {
    pub fn palier(&self) -> Palier {
        Palier::de_points(self.points)
    }

    /// Blocked right now in my eyes.
    pub fn bloque(&self) -> bool {
        self.bloque_a(maintenant_ms())
    }

    pub fn bloque_a(&self, horodatage: u64) -> bool {
        self.blocage.is_some_and(|(debut, fin)| horodatage >= debut && horodatage < fin)
    }

    /// The point table, applied to verified evidence.
    pub fn calculer(p: &PreuvesScore) -> ScoreObserve {
        use std::collections::BTreeSet;
        let mut s = ScoreObserve::default();
        let mut ancres = BTreeSet::new();
        let mut autres = BTreeSet::new();
        for (cle, _, ancre) in &p.rencontres {
            if *ancre {
                ancres.insert(*cle);
            } else {
                autres.insert(*cle);
            }
        }
        autres.retain(|c| !ancres.contains(c));
        s.rencontres_ancrees = (ancres.len() as i64 * POINTS_RENCONTRE_ANCREE).min(PLAFOND_RENCONTRES_ANCREES);
        s.rencontres_non_ancrees =
            (autres.len() as i64 * POINTS_RENCONTRE_NON_ANCREE).min(PLAFOND_RENCONTRES_NON_ANCREES);

        // Anchored sponsorships: at most 3 counted per 30 days, by signed date (P0-2).
        let mut parrainages = p.parrainages.clone();
        parrainages.sort_by_key(|x| x.1);
        let mut comptes: Vec<u64> = vec![];
        let mut non_ancres = 0;
        for (_, date, ancre, partages) in &parrainages {
            if *ancre {
                let recents = comptes
                    .iter()
                    .filter(|t| date.saturating_sub(**t) < crate::limites::PERIODE_PARRAINAGE_MS)
                    .count();
                if recents < crate::limites::PARRAINAGES_COMPTES_PAR_PERIODE {
                    comptes.push(*date);
                    s.parrainages += rendement_parrainage(POINTS_PARRAINAGE_ANCRE, *partages);
                }
            } else {
                non_ancres += rendement_parrainage(POINTS_PARRAINAGE_NON_ANCRE, *partages);
            }
        }
        s.parrainages += non_ancres.min(PLAFOND_PARRAINAGES_NON_ANCRES);

        // Seniority counts only anchored evidence: an accomplice can sign any date.
        let plus_ancienne = p
            .rencontres
            .iter()
            .filter(|r| r.2)
            .map(|r| r.1)
            .chain(p.parrainages.iter().filter(|x| x.2).map(|x| x.1))
            .min();
        if let Some(t) = plus_ancienne {
            let semaines = (p.maintenant.saturating_sub(t) / SEMAINE_MS) as i64;
            s.anciennete = (semaines * POINTS_ANCIENNETE_SEMAINE).min(PLAFOND_ANCIENNETE);
        }
        s.activite = (p.jours_actifs as i64 * POINTS_ACTIVITE_JOUR).min(PLAFOND_ACTIVITE);
        s.sanctions = p.sanctions.iter().map(|x| -x.1.abs()).sum();
        s.historique = p.historique;
        s.points = s.rencontres_ancrees
            + s.rencontres_non_ancrees
            + s.parrainages
            + s.anciennete
            + s.activite
            + s.sanctions
            + s.historique;

        // Below the threshold because of decisions: every post signed from the first of the
        // latest decisions until 7 days after the last one is refused (even received later).
        if let Some(derniere) = p.sanctions.iter().filter(|x| x.1 != 0).map(|x| x.0).max() {
            if s.points < SEUIL_BLOCAGE {
                let debut = p
                    .sanctions
                    .iter()
                    .filter(|x| x.1 != 0 && x.0.saturating_add(DUREE_BLOCAGE_MS) > derniere)
                    .map(|x| x.0)
                    .min()
                    .unwrap_or(derniere);
                s.blocage = Some((debut, derniere.saturating_add(DUREE_BLOCAGE_MS)));
            }
        }
        s
    }
}

impl Compte {
    /// Keys whose evidence is anchored for me: me, and my contacts met in person.
    pub(crate) fn ancres(&self) -> Resultat<std::collections::BTreeSet<crate::CleAuteur>> {
        let mut a: std::collections::BTreeSet<crate::CleAuteur> = self
            .depot
            .contacts()?
            .into_iter()
            .filter(|c| c.rencontre_prouvee())
            .map(|c| c.cle)
            .collect();
        a.insert(self.cle());
        Ok(a)
    }

    /// The evidence I hold about a person, verified, ready for the point table.
    pub fn preuves_score(&self, cle: &crate::CleAuteur) -> Resultat<PreuvesScore> {
        let ancres = self.ancres()?;
        let rencontres = self
            .rencontres_connues(cle)?
            .into_iter()
            .filter_map(|r| r.autre(cle).map(|o| (o, r.horodatage(), ancres.contains(&o))))
            .collect();
        let siens = self.parrainages_connus(cle)?;
        let ses_parrains: Vec<crate::CleAuteur> = siens.iter().map(|p| p.contenu.parrain).collect();
        let mut parrainages = vec![];
        for p in siens {
            let parrain = p.contenu.parrain;
            // Ring density, as in P0-2: sponsors shared by the sponsor and the sponsee, plus
            // one if the sponsee also vouches for the sponsor.
            let parrains_du_parrain: Vec<crate::CleAuteur> =
                self.parrainages_connus(&parrain)?.iter().map(|q| q.contenu.parrain).collect();
            let communs = ses_parrains
                .iter()
                .filter(|s| **s != parrain && parrains_du_parrain.contains(s))
                .count();
            let partages = communs + usize::from(parrains_du_parrain.contains(cle));
            parrainages.push((parrain, p.contenu.horodatage, ancres.contains(&parrain), partages));
        }
        Ok(PreuvesScore {
            maintenant: maintenant_ms(),
            rencontres,
            parrainages,
            jours_actifs: self.jours_actifs(cle)?,
            sanctions: self.sanctions_observees(cle)?,
            historique: self.historique_simulation(cle)?,
        })
    }

    /// The score this person has in my eyes, from the evidence I hold (P0-5). It decides
    /// whether I accept their advanced publications; my own local score decides nothing for
    /// anyone else.
    pub fn score_observe(&self, cle: &crate::CleAuteur) -> Resultat<ScoreObserve> {
        Ok(ScoreObserve::calculer(&self.preuves_score(cle)?))
    }

    pub fn palier_observe(&self, cle: &crate::CleAuteur) -> Resultat<Palier> {
        Ok(self.score_observe(cle)?.palier())
    }
}

#[cfg(test)]
mod tests_observe {
    use super::*;
    use crate::identite::tests::rencontre_entre;
    use crate::{CleAuteur, Identite};

    fn cle(i: u8) -> CleAuteur {
        CleAuteur([i; 32])
    }

    const T: u64 = 1_800_000_000_000;

    #[test]
    fn table_des_points() {
        // 15 people met, of whom 4 anchored; 3 sponsors, 2 anchored; 20 active days; 12 weeks.
        let mut p = PreuvesScore {
            maintenant: T + 12 * SEMAINE_MS,
            jours_actifs: 20,
            ..Default::default()
        };
        for i in 0..15 {
            p.rencontres.push((cle(i), T + i as u64, i < 4));
        }
        p.parrainages = vec![(cle(0), T, true, 0), (cle(1), T + JOUR_MS, true, 1), (cle(20), T, false, 0)];
        let s = ScoreObserve::calculer(&p);
        assert_eq!(s.rencontres_ancrees, 24);
        assert_eq!(s.rencontres_non_ancrees, 20, "11 × 2 capped at 20");
        assert_eq!(s.parrainages, 10 + 5 + 3);
        assert_eq!(s.anciennete, 12);
        assert_eq!(s.activite, 40);
        assert_eq!(s.points, 24 + 20 + 18 + 12 + 40);
        assert_eq!(s.palier(), Palier::Tilleul, "an honest regular user after 3 months");
    }

    #[test]
    fn parrainages_non_ancres_plafonnes_et_anciennete_ancree_seulement() {
        let mut p = PreuvesScore {
            maintenant: T + 40 * SEMAINE_MS,
            ..Default::default()
        };
        for i in 0..10 {
            // Unanchored evidence "signed" a year ago by accomplices.
            p.parrainages.push((cle(i), T - 52 * SEMAINE_MS, false, 0));
            p.rencontres.push((cle(i), T - 52 * SEMAINE_MS, false));
        }
        let s = ScoreObserve::calculer(&p);
        assert_eq!(s.parrainages, PLAFOND_PARRAINAGES_NON_ANCRES);
        assert_eq!(s.anciennete, 0, "seniority ignores unanchored evidence");
        // Anchored sponsorships: 3 per 30 days at most.
        let mut q = PreuvesScore {
            maintenant: T,
            ..Default::default()
        };
        for i in 0..5 {
            q.parrainages.push((cle(i), T + i as u64, true, 0));
        }
        assert_eq!(ScoreObserve::calculer(&q).parrainages, 30);
    }

    #[test]
    fn blocage_observe_sept_jours() {
        let mut p = PreuvesScore {
            maintenant: T + JOUR_MS,
            rencontres: vec![(cle(1), T - 10 * JOUR_MS, true)],
            sanctions: vec![(T, -SANCTION_RETRAIT), (T + 1, -SANCTION_RETRAIT)],
            ..Default::default()
        };
        let s = ScoreObserve::calculer(&p);
        assert_eq!(s.points, 6 + 1 - 50);
        assert!(s.bloque_a(T + 2 * JOUR_MS));
        assert!(!s.bloque_a(T - 1), "posts signed before the decision stay");
        p.maintenant = T + 8 * JOUR_MS;
        let s = ScoreObserve::calculer(&p);
        assert!(!s.bloque_a(T + 8 * JOUR_MS), "after 7 days");
        assert!(s.bloque_a(T + 2 * JOUR_MS), "what was signed during the block stays refused");
    }

    /// Hand-built evidence in a real account: my contact's meetings count as anchored.
    #[test]
    fn score_observe_depuis_un_paquet() {
        let mut r = Compte::creer(Box::new(crate::StockageMemoire::nouveau()), "R", 46.5, 6.6).unwrap();
        let mut ami = Compte::creer(Box::new(crate::StockageMemoire::nouveau()), "Ami", 46.5, 6.6).unwrap();
        crate::rencontre::se_rencontrer(&mut r, &mut ami).unwrap();
        let x = Identite::generer("X", 46.5, 6.6).unwrap();
        let inconnus: Vec<Identite> = (0..3).map(|i| Identite::generer(&format!("I{i}"), 46.5, 6.6).unwrap()).collect();
        let mut rencontres = vec![rencontre_entre(&x, ami.identite())];
        rencontres.extend(inconnus.iter().map(|i| rencontre_entre(&x, i)));
        let paquet = crate::attestations::Attestations::construire(x.cle_publique(), rencontres, vec![]);
        assert!(r.recevoir_attestations(paquet).unwrap());
        let s = r.score_observe(&x.cle_publique()).unwrap();
        assert_eq!(s.rencontres_ancrees, 6);
        assert_eq!(s.rencontres_non_ancrees, 6);
        assert_eq!(s.palier(), Palier::Pousse);
    }
}
