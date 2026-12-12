//! What a receiver refuses before keeping a post, beyond signatures and manifests
//! (security brief P0-5 and P1-1). Every refusal is counted in `Bilan.rejetes`.
//!
//! - A post removed by a jury, or waiting for the edit a jury required, is not taken back,
//!   even if the author's manifest still lists it.
//! - **Observed block**: an author whose observed score fell below `SEUIL_BLOCAGE` because of a
//!   decision less than 7 days old has every post signed in that window refused, whatever its
//!   kind.
//! - **Advanced publications** (discussion, article, votation) are accepted only if *I* can
//!   verify, from evidence I hold, that the root author has the tier (`palier_observe`) and
//!   the weekly quota; votations also within the number open at once. A publication signed
//!   more than 10 minutes in the future is refused. These refusals are also counted in
//!   `Bilan.rejetes_palier` and told to the author ("not accepted by N contacts").
//!
//! What I already hold stays when a tier drops: what is already published stays.

use std::collections::BTreeSet;

use crate::compte::Controle;
use crate::limites::{AVANCE_FUTUR_MAX_MS, FENETRE_QUOTA_MS};
use crate::post::{Genre, GenreAvance};
use crate::score::Palier;
use crate::{maintenant_ms, CleAuteur, Compte, Post, Resultat};

const PREFIXE_BONUS: &str = "bonus_simulation:";

impl Compte {
    /// Decides whether a received (and already verified) post may be kept.
    pub(crate) fn controler_post(&self, post: &Post) -> Resultat<Controle> {
        let racine = post.racine();
        let moi = self.cle();
        if self
            .depot
            .reglage(&format!("masque_jury:{}", racine.id()))?
            .is_some()
        {
            return Ok(Controle::Refuse);
        }
        if self.depot.post(&post.id())?.is_some() {
            return Ok(Controle::Accepte);
        }
        let mut auteurs = vec![post.contenu.auteur];
        if racine.contenu.auteur != post.contenu.auteur {
            auteurs.push(racine.contenu.auteur);
        }
        for cle in auteurs {
            if cle != moi && !self.sanctions_observees(&cle)?.is_empty() {
                let s = self.score_observe(&cle)?;
                if s.bloque_a(post.contenu.horodatage) || s.bloque_a(racine.contenu.horodatage) {
                    return Ok(Controle::Refuse);
                }
            }
        }
        let Some(genre) = racine.contenu.genre.avance() else {
            return Ok(Controle::Accepte);
        };
        let auteur = racine.contenu.auteur;
        if auteur == moi {
            return Ok(Controle::Accepte);
        }
        let maintenant = maintenant_ms();
        if racine.contenu.horodatage > maintenant + AVANCE_FUTUR_MAX_MS {
            return Ok(Controle::Refuse);
        }
        let palier = self.palier_observe(&auteur)?;
        if palier < Palier::deverrouille(genre) {
            return Ok(Controle::RefusePalier);
        }
        // Quota: what I already hold from this author, of this kind, signed this week. An
        // edit replaces its previous version, it does not count twice.
        let tenues: Vec<Post> = self
            .depot
            .posts(usize::MAX)?
            .into_iter()
            .map(|p| p.racine().clone())
            .filter(|r| r.contenu.auteur == auteur && r.contenu.genre.avance() == Some(genre))
            .collect();
        let remplacees: BTreeSet<String> = tenues
            .iter()
            .filter_map(|r| r.contenu.remplace.clone())
            .chain(racine.contenu.remplace.clone())
            .collect();
        let mut ids: BTreeSet<String> = BTreeSet::new();
        let mut ouvertes: BTreeSet<String> = BTreeSet::new();
        for r in &tenues {
            let id = r.id();
            if id == racine.id() || remplacees.contains(&id) {
                continue;
            }
            if r.contenu.horodatage + FENETRE_QUOTA_MS >= maintenant {
                ids.insert(id.clone());
            }
            if matches!(r.contenu.genre, Genre::Votation { cloture, .. } if cloture > maintenant) {
                ouvertes.insert(id);
            }
        }
        if ids.len() >= palier.quota_hebdo(genre) {
            return Ok(Controle::RefusePalier);
        }
        if genre == GenreAvance::Votation && ouvertes.len() >= palier.votations_ouvertes_max() {
            return Ok(Controle::RefusePalier);
        }
        Ok(Controle::Accepte)
    }

    /// Simulation and demo only: as if I held evidence worth `points` more about this person
    /// (the world starts with a history older than the simulation). Never call this from a
    /// real app: it only changes what this device accepts.
    #[doc(hidden)]
    pub fn regler_historique_simulation(&mut self, cle: &CleAuteur, points: i64) -> Resultat<()> {
        let cle = format!("{PREFIXE_BONUS}{}", cle.hex());
        if points == 0 {
            return self.depot.definir_reglage(&cle, None);
        }
        self.depot.definir_reglage(&cle, Some(&postcard::to_stdvec(&points)?))
    }

    pub(crate) fn historique_simulation(&self, cle: &CleAuteur) -> Resultat<i64> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_BONUS}{}", cle.hex()))?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::greffe::tests::{comptes, rencontrer, synchro, T0};
    use crate::identite::tests::rencontre_entre;
    use crate::jury::tests::{decision_de, ids};
    use crate::jury::{Choix, Graphe};
    use crate::{regler_heure_simulee, Audience, Reponse};

    const JOUR: u64 = 24 * 3600 * 1000;

    #[test]
    fn score_local_falsifie_sans_preuves_article_refuse() {
        regler_heure_simulee(Some(T0));
        let mut v = comptes(12);
        rencontrer(&mut v, 0, 1);
        v[0].regler_points_simulation(500).unwrap();
        let article = v[0]
            .publier_article("Titre", "Un long article.", None, true, Audience::tous())
            .unwrap();
        let bilan = synchro(&mut v, 1, 0).unwrap();
        assert_eq!((bilan.nouveaux, bilan.rejetes, bilan.rejetes_palier), (0, 1, 1));
        assert!(v[1].fil(10).unwrap().is_empty());
        assert_eq!(v[1].palier_observe(&v[0].cle()).unwrap(), Palier::Pousse);
        // The author learns it at the next exchange.
        synchro(&mut v, 0, 1).unwrap();
        assert_eq!(v[0].refus_de(&article.id()).unwrap(), 1);
        // Not asked again for a day.
        assert_eq!(synchro(&mut v, 1, 0).unwrap().rejetes, 0);

        // With enough anchored evidence: ten people both know, and activity I saw myself.
        for x in 2..12 {
            rencontrer(&mut v, 0, x);
            rencontrer(&mut v, 1, x);
        }
        regler_heure_simulee(Some(T0 + JOUR + 1));
        let cle = v[0].cle();
        v[1].regler_activite_simulation(&cle, 20).unwrap();
        let bilan = synchro(&mut v, 1, 0).unwrap();
        assert_eq!(v[1].palier_observe(&cle).unwrap(), Palier::Tilleul);
        assert_eq!((bilan.nouveaux, bilan.rejetes), (1, 0));
        regler_heure_simulee(None);
    }

    #[test]
    fn quota_hebdomadaire_et_date_future() {
        regler_heure_simulee(Some(T0));
        let mut v = comptes(2);
        rencontrer(&mut v, 0, 1);
        v[0].regler_points_simulation(500).unwrap();
        let cle = v[0].cle();
        v[1].regler_activite_simulation(&cle, 10).unwrap();
        for i in 0..3 {
            v[0].publier_discussion(&format!("Sujet {i}"), "Parlons-en.", Audience::tous())
                .unwrap();
        }
        assert_eq!(v[1].palier_observe(&cle).unwrap(), Palier::JeuneTilleul);
        let bilan = synchro(&mut v, 1, 0).unwrap();
        assert_eq!((bilan.nouveaux, bilan.rejetes_palier), (2, 1), "2 per week at Young linden");

        // Signed an hour in the future.
        let mut w = comptes(2);
        rencontrer(&mut w, 0, 1);
        w[0].regler_points_simulation(500).unwrap();
        let cle = w[0].cle();
        w[1].regler_activite_simulation(&cle, 10).unwrap();
        regler_heure_simulee(Some(T0 + 3600 * 1000));
        w[0].publier_discussion("Demain", "En avance.", Audience::tous()).unwrap();
        regler_heure_simulee(Some(T0));
        let bilan = synchro(&mut w, 1, 0).unwrap();
        assert_eq!((bilan.nouveaux, bilan.rejetes, bilan.rejetes_palier), (0, 1, 0));
        regler_heure_simulee(None);
    }

    #[test]
    fn relais_d_article_sans_les_preuves_de_l_auteur_refuse() {
        regler_heure_simulee(Some(T0));
        // 0 author, 1 relays to 2 (not a contact of 0); 3..13 know both 0 and 2.
        let mut v = comptes(13);
        rencontrer(&mut v, 0, 1);
        rencontrer(&mut v, 1, 2);
        for x in 3..13 {
            rencontrer(&mut v, 0, x);
            rencontrer(&mut v, 2, x);
        }
        v[0].regler_points_simulation(500).unwrap();
        let cle = v[0].cle();
        v[1].regler_historique_simulation(&cle, 200).unwrap();
        v[2].regler_activite_simulation(&cle, 20).unwrap();
        let article = v[0]
            .publier_article("Titre", "Un long article.", None, true, Audience::tous())
            .unwrap();
        synchro(&mut v, 1, 0).unwrap();
        v[1].relayer(&article, "À lire").unwrap();
        // Without the root author's evidence: refused.
        let demande = v[2].demande(v[1].cle(), b"s", b"c").unwrap();
        let mut reponse = v[1].repondre(&demande, b"s", b"c");
        let Reponse::Contenu { attestations_tiers, .. } = &mut reponse else { panic!() };
        assert_eq!(attestations_tiers.len(), 1, "the relayer carries the root author's bundle");
        attestations_tiers.clear();
        let un = v[1].cle();
        let bilan = v[2].integrer(un, reponse).unwrap();
        assert_eq!(bilan.rejetes_palier, 1);
        // With it: accepted.
        regler_heure_simulee(Some(T0 + JOUR + 1));
        v[2].regler_activite_simulation(&cle, 20).unwrap();
        let bilan = synchro(&mut v, 2, 1).unwrap();
        assert_eq!((bilan.nouveaux, bilan.rejetes), (1, 0));
        regler_heure_simulee(None);
    }

    #[test]
    fn blocage_observe_apres_deux_retraits() {
        regler_heure_simulee(Some(T0));
        let mut v = comptes(2);
        rencontrer(&mut v, 0, 1);
        let p1 = v[0].publier("Premier post insultant", None, true, Audience::tous()).unwrap();
        let p2 = v[0].publier("Second post insultant", None, true, Audience::tous()).unwrap();
        synchro(&mut v, 1, 0).unwrap();
        // A jury around 0 (hand-built: 0 — x — five people).
        let gens = ids(6);
        let mut g = Graphe::default();
        g.ajouter_rencontre(&rencontre_entre(v[0].identite(), &gens[0]));
        for j in &gens[1..] {
            g.ajouter_rencontre(&rencontre_entre(&gens[0], j));
        }
        regler_heure_simulee(Some(T0 + 1000));
        for p in [&p1, &p2] {
            let d = decision_de(&gens, &g, p, Choix::Retirer);
            assert!(v[1].recevoir_decision(d).unwrap());
        }
        assert!(v[1].fil(10).unwrap().is_empty(), "removed");
        let cle = v[0].cle();
        assert!(v[1].score_observe(&cle).unwrap().blocage.is_some());
        regler_heure_simulee(Some(T0 + JOUR));
        v[0].publier("Un post ordinaire", None, true, Audience::tous()).unwrap();
        let bilan = synchro(&mut v, 1, 0).unwrap();
        assert_eq!((bilan.nouveaux, bilan.rejetes), (0, 1), "every post refused during the block");
        assert!(v[1].fil(10).unwrap().is_empty());
        regler_heure_simulee(Some(T0 + 8 * JOUR));
        v[0].publier("Une semaine plus tard", None, true, Audience::tous()).unwrap();
        let bilan = synchro(&mut v, 1, 0).unwrap();
        assert_eq!(bilan.nouveaux, 1, "the new post is accepted after the block");
        assert_eq!(bilan.rejetes, 1, "the one signed during the block stays refused");
        assert_eq!(v[1].fil(10).unwrap().len(), 1);
        regler_heure_simulee(None);
    }
}
