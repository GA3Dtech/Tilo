//! Evidence bundles (security brief P0-5, `docs/design/score-verifiable.md`).
//!
//! An author hands their contacts the signed evidence of their history: the meetings they took
//! part in (`Rencontre`, signed by both people) and the sponsorships they received (each bound
//! to a meeting). Every element is self-signed; the bundle is not. A receiver verifies each
//! element once, keeps the bundle, and computes from it the author's *observed* score
//! (`Compte::score_observe`): the tier others grant you is computed on their device, from
//! evidence they can check, never taken from your own.
//!
//! Bundles of people who are not my contacts arrive too: the root author of a relayed advanced
//! publication, and the contacts of my contacts (asked with `Demande.attestations_de`), so a
//! reporter can see the graph two hops around an author and draw a jury (`jury.rs`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::limites::{
    ACTIVITE_FENETRE_MS, ATTESTATIONS_MAX_OCTETS, ATTESTATIONS_PARRAINAGES_MAX, ATTESTATIONS_RENCONTRES_ANCIENNES,
    ATTESTATIONS_RENCONTRES_MAX,
};
use crate::{maintenant_ms, CleAuteur, Compte, Erreur, Parrainage, Rencontre, Resultat};

const PREFIXE_ATTESTATIONS: &str = "attest:";
const PREFIXE_ACTIVITE: &str = "activite:";
const JOUR_MS: u64 = 24 * 3600 * 1000;

/// An author's evidence bundle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attestations {
    pub auteur: CleAuteur,
    /// Meetings the author took part in (the 16 oldest and the 48 most recent).
    pub rencontres: Vec<Rencontre>,
    /// Sponsorships the author received, each with its meeting.
    pub parrainages: Vec<Parrainage>,
}

/// A verified bundle as kept by a receiver.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Detenues {
    attestations: Attestations,
    recu_le: u64,
}

impl Attestations {
    /// What a requester sends to say which version it holds.
    pub fn empreinte(&self) -> [u8; 32] {
        *blake3::hash(&postcard::to_stdvec(self).unwrap_or_default()).as_bytes()
    }

    pub fn octets(&self) -> usize {
        postcard::to_stdvec(self).map(|v| v.len()).unwrap_or(usize::MAX)
    }

    /// Keeps only what anyone can check: meetings signed by both, with the author in them;
    /// sponsorships of the author, valid with their meeting. A bundle over the limits is
    /// refused as a whole (an honest device never sends one).
    pub fn verifiees(mut self) -> Resultat<Attestations> {
        if self.rencontres.len() > ATTESTATIONS_RENCONTRES_MAX
            || self.parrainages.len() > ATTESTATIONS_PARRAINAGES_MAX
            || self.octets() > ATTESTATIONS_MAX_OCTETS
        {
            return Err(Erreur::Refus("attestations trop volumineuses".into()));
        }
        let auteur = self.auteur;
        let mut vues = BTreeSet::new();
        self.rencontres
            .retain(|r| r.autre(&auteur).is_some() && r.verifier().is_ok() && vues.insert(r.id()));
        let mut parrains = BTreeSet::new();
        self.parrainages
            .retain(|p| p.contenu.filleul == auteur && p.verifier().is_ok() && parrains.insert(p.contenu.parrain));
        Ok(self)
    }

    /// Builds a bundle within the limits: the oldest meetings (seniority) and the most recent
    /// ones, the most recent sponsorships, then trimmed to the byte limit.
    pub fn construire(auteur: CleAuteur, mut rencontres: Vec<Rencontre>, mut parrainages: Vec<Parrainage>) -> Self {
        rencontres.sort_by_key(|r| r.horodatage());
        rencontres.dedup_by_key(|r| r.id());
        if rencontres.len() > ATTESTATIONS_RENCONTRES_MAX {
            let recentes = ATTESTATIONS_RENCONTRES_MAX - ATTESTATIONS_RENCONTRES_ANCIENNES;
            let debut_recentes = rencontres.len() - recentes;
            let mut garde: Vec<Rencontre> = rencontres[..ATTESTATIONS_RENCONTRES_ANCIENNES].to_vec();
            garde.extend_from_slice(&rencontres[debut_recentes..]);
            rencontres = garde;
        }
        parrainages.sort_by_key(|p| std::cmp::Reverse(p.contenu.horodatage));
        parrainages.truncate(ATTESTATIONS_PARRAINAGES_MAX);
        let mut a = Attestations {
            auteur,
            rencontres,
            parrainages,
        };
        while a.octets() > ATTESTATIONS_MAX_OCTETS {
            if a.parrainages.pop().is_some() {
                continue;
            }
            // Drop the most recent meetings beyond the oldest ones.
            if a.rencontres.len() > ATTESTATIONS_RENCONTRES_ANCIENNES {
                a.rencontres.remove(ATTESTATIONS_RENCONTRES_ANCIENNES);
            } else if a.rencontres.pop().is_none() {
                break;
            }
        }
        a
    }
}

impl Compte {
    /// My own bundle: my signed meetings (kept with my contacts) and the sponsorships I received.
    pub fn mes_attestations(&self) -> Resultat<Attestations> {
        let rencontres = self.depot.contacts()?.into_iter().filter_map(|c| c.rencontre).collect();
        Ok(Attestations::construire(
            self.cle(),
            rencontres,
            self.depot.parrainages_recus()?,
        ))
    }

    /// The verified bundle I hold for this person, and when I received it.
    pub fn attestations_de(&self, cle: &CleAuteur) -> Resultat<Option<(Attestations, u64)>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_ATTESTATIONS}{}", cle.hex()))?
            .and_then(|b| postcard::from_bytes::<Detenues>(&b).ok())
            .map(|d| (d.attestations, d.recu_le)))
    }

    /// Verifies and keeps a bundle (replaces the one I held for that person).
    /// Returns `false` if it was refused.
    pub fn recevoir_attestations(&mut self, attestations: Attestations) -> Resultat<bool> {
        if attestations.auteur == self.cle() {
            return Ok(false);
        }
        let Ok(a) = attestations.verifiees() else {
            return Ok(false);
        };
        let cle = format!("{PREFIXE_ATTESTATIONS}{}", a.auteur.hex());
        let d = Detenues {
            attestations: a,
            recu_le: maintenant_ms(),
        };
        self.depot.definir_reglage(&cle, Some(&postcard::to_stdvec(&d)?))?;
        Ok(true)
    }

    /// Every bundle I hold, by author.
    pub(crate) fn toutes_attestations(&self) -> Resultat<BTreeMap<CleAuteur, Attestations>> {
        let mut tout = BTreeMap::new();
        for (_, b) in self.depot.reglages(PREFIXE_ATTESTATIONS)? {
            if let Ok(d) = postcard::from_bytes::<Detenues>(&b) {
                tout.insert(d.attestations.auteur, d.attestations);
            }
        }
        Ok(tout)
    }

    /// Hash of the bundle I hold for this person (zero if none): sent in my requests so the
    /// author resends it only when it changed.
    pub(crate) fn empreinte_attestations(&self, cle: &CleAuteur) -> Resultat<[u8; 32]> {
        Ok(self.attestations_de(cle)?.map(|(a, _)| a.empreinte()).unwrap_or([0; 32]))
    }

    /// Meetings of a person known to me: their bundle, plus our own meeting if any.
    pub fn rencontres_connues(&self, cle: &CleAuteur) -> Resultat<Vec<Rencontre>> {
        if *cle == self.cle() {
            return Ok(self.mes_attestations()?.rencontres);
        }
        let mut liste = self.attestations_de(cle)?.map(|(a, _)| a.rencontres).unwrap_or_default();
        if let Some(r) = self.depot.contact(cle)?.and_then(|c| c.rencontre) {
            if !liste.iter().any(|x| x.id() == r.id()) {
                liste.push(r);
            }
        }
        Ok(liste)
    }

    /// Sponsorships received by a person, as known to me.
    pub fn parrainages_connus(&self, cle: &CleAuteur) -> Resultat<Vec<Parrainage>> {
        if *cle == self.cle() {
            return self.depot.parrainages_recus();
        }
        let mut liste = self.attestations_de(cle)?.map(|(a, _)| a.parrainages).unwrap_or_default();
        if let Some(c) = self.depot.contact(cle)? {
            for p in c.parrainages {
                if !liste.iter().any(|x| x.contenu.parrain == p.contenu.parrain) && p.verifier().is_ok() {
                    liste.push(p);
                }
            }
        }
        Ok(liste)
    }

    // --- Observed activity ---

    /// "I received a fresh post from this person today": one entry per day, 90 days.
    pub(crate) fn noter_activite(&mut self, cle: &CleAuteur) -> Resultat<()> {
        let maintenant = maintenant_ms();
        let jour = maintenant / JOUR_MS;
        let mut jours = self.jours_actifs_bruts(cle)?;
        if jours.contains(&jour) {
            return Ok(());
        }
        let plus_ancien = maintenant.saturating_sub(ACTIVITE_FENETRE_MS) / JOUR_MS;
        jours.retain(|j| *j >= plus_ancien);
        jours.push(jour);
        self.depot.definir_reglage(
            &format!("{PREFIXE_ACTIVITE}{}", cle.hex()),
            Some(&postcard::to_stdvec(&jours)?),
        )
    }

    fn jours_actifs_bruts(&self, cle: &CleAuteur) -> Resultat<Vec<u64>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_ACTIVITE}{}", cle.hex()))?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    /// Distinct days, in the last 90, on which I received a fresh post from this person.
    pub fn jours_actifs(&self, cle: &CleAuteur) -> Resultat<usize> {
        let plus_ancien = maintenant_ms().saturating_sub(ACTIVITE_FENETRE_MS) / JOUR_MS;
        Ok(self.jours_actifs_bruts(cle)?.into_iter().filter(|j| *j >= plus_ancien).count())
    }

    /// Simulation and tests only: as if I had seen fresh posts from this person on `jours`
    /// distinct days (the world starts with a history).
    #[doc(hidden)]
    pub fn regler_activite_simulation(&mut self, cle: &CleAuteur, jours: u64) -> Resultat<()> {
        let aujourd_hui = maintenant_ms() / JOUR_MS;
        let liste: Vec<u64> = (0..jours.min(90)).map(|i| aujourd_hui - i).collect();
        self.depot.definir_reglage(
            &format!("{PREFIXE_ACTIVITE}{}", cle.hex()),
            Some(&postcard::to_stdvec(&liste)?),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identite::tests::rencontre_entre;
    use crate::{Identite, StockageMemoire};

    #[test]
    fn un_paquet_ne_garde_que_le_verifiable() {
        let a = Identite::generer("Alice", 46.5, 6.6).unwrap();
        let b = Identite::generer("Bob", 46.5, 6.6).unwrap();
        let c = Identite::generer("Carole", 46.5, 6.6).unwrap();
        let ab = rencontre_entre(&a, &b);
        let bc = rencontre_entre(&b, &c);
        let mut falsifiee = rencontre_entre(&a, &c);
        falsifiee.contenu.horodatage += 1;
        let p = b.parrainer(&a.invitation(None, vec![]), &ab).unwrap();
        let paquet = Attestations {
            auteur: a.cle_publique(),
            rencontres: vec![ab.clone(), bc, falsifiee, ab],
            parrainages: vec![p],
        }
        .verifiees()
        .unwrap();
        assert_eq!(paquet.rencontres.len(), 1, "foreign, forged and duplicate meetings dropped");
        assert_eq!(paquet.parrainages.len(), 1);
    }

    #[test]
    fn un_paquet_trop_gros_est_refuse_et_le_mien_tronque() {
        let a = Identite::generer("Alice", 46.5, 6.6).unwrap();
        let autres: Vec<Identite> = (0..70)
            .map(|i| Identite::generer(&format!("P{i}"), 46.5, 6.6).unwrap())
            .collect();
        let rencontres: Vec<Rencontre> = autres.iter().map(|o| rencontre_entre(&a, o)).collect();
        let trop = Attestations {
            auteur: a.cle_publique(),
            rencontres: rencontres.clone(),
            parrainages: vec![],
        };
        assert!(trop.clone().verifiees().is_err());
        let construit = Attestations::construire(a.cle_publique(), rencontres, vec![]);
        assert_eq!(construit.rencontres.len(), ATTESTATIONS_RENCONTRES_MAX);
        assert!(construit.octets() <= ATTESTATIONS_MAX_OCTETS);
        assert!(construit.verifiees().is_ok());
    }

    #[test]
    fn activite_observee_par_jour() {
        crate::regler_heure_simulee(Some(1_800_000_000_000));
        let mut r = Compte::creer(Box::new(StockageMemoire::nouveau()), "R", 46.5, 6.6).unwrap();
        let x = Identite::generer("X", 46.5, 6.6).unwrap().cle_publique();
        r.noter_activite(&x).unwrap();
        r.noter_activite(&x).unwrap();
        assert_eq!(r.jours_actifs(&x).unwrap(), 1);
        crate::regler_heure_simulee(Some(1_800_000_000_000 + JOUR_MS));
        r.noter_activite(&x).unwrap();
        assert_eq!(r.jours_actifs(&x).unwrap(), 2);
        crate::regler_heure_simulee(Some(1_800_000_000_000 + 100 * JOUR_MS));
        assert_eq!(r.jours_actifs(&x).unwrap(), 0, "older than 90 days");
        crate::regler_heure_simulee(None);
    }
}
