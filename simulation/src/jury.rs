//! Moderation in the simulated world, on the real core protocol (security brief P1-1).
//!
//! Nothing here decides anything: reports, convocations, verdicts and decisions are made by
//! each person's own `Compte` and travel by the simulated sync (sealed mail along signed
//! meetings). The world only reads each device to show it, and writes the journal.

use noyau::{Choix, IssueSignalement, Motif, Resultat};

use crate::{de, extrait, GenreEvenement, Monde};

/// A case one person was drawn to judge (the reporter is never named).
#[derive(Clone, Debug, PartialEq)]
pub struct VueDossier {
    pub id: [u8; 32],
    pub auteur: String,
    pub texte: String,
    pub motif: Motif,
    pub precision: String,
    pub taille: usize,
    pub ouvert_le: u64,
    pub mon_choix: Option<Choix>,
}

/// A case I opened by reporting a post (my screen only).
#[derive(Clone, Debug, PartialEq)]
pub struct VueSignalement {
    pub id: [u8; 32],
    pub auteur: String,
    pub texte: String,
    pub motif: Motif,
    pub taille: usize,
    pub verdicts: usize,
    pub issue: Option<Choix>,
    pub non_juge: bool,
}

/// A decision about one of my posts.
#[derive(Clone, Debug, PartialEq)]
pub struct VueDecision {
    pub id: [u8; 32],
    pub texte: String,
    pub issue: Choix,
    pub date: u64,
    pub jures: usize,
    pub contestee: bool,
}

fn prenom_de(nom: &str) -> String {
    nom.split(' ').next().unwrap_or(nom).to_string()
}

impl Monde {
    /// Reports a post: hidden for this person at once; if enough independent people live
    /// around the author, a jury is drawn and convened by sealed mail.
    pub fn signaler(
        &mut self,
        personne: usize,
        id: &str,
        motif: Motif,
        precision: &str,
    ) -> Resultat<IssueSignalement> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        let post = self.trouver(personne, id)?;
        let auteur = prenom_de(&post.racine().contenu.nom_auteur);
        let issue = self.compte_mut(personne).signaler(id, motif, precision)?;
        let n = self.personnes[personne].prenom.clone();
        let texte = match &issue {
            IssueSignalement::JuryConvoque { taille } => format!(
                "{n} signale un post {} (« {} »). Il disparaît pour {n} seulement. {taille} personnes tirées au sort \
                 autour {} (à deux rencontres, trois si trop peu), sans lien avec {n}, reçoivent le dossier par courrier scellé : \
                 aucune ne saura qui a signalé.",
                de(&auteur),
                motif.nom(),
                de(&auteur)
            ),
            IssueSignalement::PasDeJury => format!(
                "{n} signale un post {}. Trop peu de personnes indépendantes vivent autour {} pour former un jury : \
                 le post disparaît pour {n} seulement, et personne n'est sanctionné.",
                de(&auteur),
                de(&auteur)
            ),
            IssueSignalement::DejaEnCours => format!("{n} signale de nouveau un post déjà en examen."),
            IssueSignalement::DejaJuge(_) => format!(
                "{n} signale un post déjà jugé. Il n'est pas rejugé : il disparaît seulement pour {n}."
            ),
        };
        self.noter(GenreEvenement::Moderation, texte);
        Ok(issue)
    }

    /// A juror signs their verdict; it goes back to the clerk by sealed mail.
    pub fn juger(&mut self, personne: usize, dossier: &[u8; 32], choix: Choix) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        self.compte_mut(personne).juger(dossier, choix.clone())?;
        let n = self.personnes[personne].prenom.clone();
        let libelle = match &choix {
            Choix::Maintenir => "maintenir".to_string(),
            Choix::Retirer => "retirer".to_string(),
            Choix::Modifier(t) => format!("demander une modification (« {t} »)"),
        };
        self.noter(
            GenreEvenement::Moderation,
            format!("{n}, juré·e, signe son verdict : {libelle}. Il repart par le même chemin, scellé."),
        );
        Ok(())
    }

    pub fn dossiers_a_juger(&self, personne: usize) -> Vec<VueDossier> {
        self.appliquer_heure();
        self.compte(personne)
            .dossiers_a_juger()
            .unwrap_or_default()
            .into_iter()
            .map(|d| VueDossier {
                id: d.dossier,
                auteur: prenom_de(&d.post.contenu.nom_auteur),
                texte: d.post.contenu.texte.clone(),
                motif: d.motif,
                precision: d.precision,
                taille: d.taille,
                ouvert_le: d.ouvert_le,
                mon_choix: d.mon_choix,
            })
            .collect()
    }

    pub fn mes_signalements(&self, personne: usize) -> Vec<VueSignalement> {
        self.compte(personne)
            .mes_signalements()
            .unwrap_or_default()
            .into_iter()
            .map(|s| VueSignalement {
                id: s.dossier,
                auteur: prenom_de(&s.post.contenu.nom_auteur),
                texte: s.post.contenu.texte.clone(),
                motif: s.motif,
                taille: s.taille,
                verdicts: s.verdicts,
                issue: s.issue,
                non_juge: s.non_juge,
            })
            .collect()
    }

    /// Decisions about this person's posts, as their own device holds them.
    pub fn decisions_sur(&self, personne: usize) -> Vec<VueDecision> {
        self.compte(personne)
            .decisions_sur_moi()
            .unwrap_or_default()
            .into_iter()
            .map(|(d, contestee)| VueDecision {
                id: d.id(),
                texte: d.dossier.post.contenu.texte.clone(),
                issue: d.issue.clone(),
                date: d.date(),
                jures: d.dossier.jury.len(),
                contestee,
            })
            .collect()
    }

    /// How each contact of this person sees them: the tier each computes from the evidence it
    /// holds (P0-5). Name, tier, points.
    pub fn vu_par(&self, personne: usize) -> Vec<(String, noyau::Palier, i64)> {
        self.appliquer_heure();
        let cle = self.compte(personne).cle();
        let mut liste = vec![];
        for c in self.compte(personne).contacts().unwrap_or_default() {
            let Some(autre) = self.personne_de_cle(&c.cle) else { continue };
            if self.personnes[autre].debranchee || !self.compte(autre).est_contact(&cle).unwrap_or(false) {
                continue;
            }
            if let Ok(s) = self.compte(autre).score_observe(&cle) {
                liste.push((c.nom.clone(), s.palier(), s.points));
            }
        }
        liste
    }

    /// The people with an open case about a post starting with `debut` (guided tour).
    pub fn jures_convoques(&self, debut: &str) -> Vec<(usize, [u8; 32])> {
        (0..self.personnes.len())
            .filter_map(|p| {
                self.dossiers_a_juger(p)
                    .into_iter()
                    .find(|d| d.texte.starts_with(debut) && d.mon_choix.is_none())
                    .map(|d| (p, d.id))
            })
            .collect()
    }

    /// Journal: each decision once, when its author's device receives it.
    pub(crate) fn annoncer_decisions(&mut self) {
        for p in 0..self.personnes.len() {
            for d in self.decisions_sur(p) {
                if !self.decisions_annoncees.insert(d.id) {
                    continue;
                }
                let a = self.personnes[p].prenom.clone();
                let quoi = match &d.issue {
                    Choix::Maintenir => format!(
                        "le post {} (« {} ») est jugé acceptable. Un nouveau signalement ne le fera pas rejuger.",
                        de(&a),
                        extrait(&d.texte)
                    ),
                    Choix::Retirer => format!(
                        "le post {} (« {} ») est retiré partout, relais compris (−{} points ; ses parrains −{} chacun).",
                        de(&a),
                        extrait(&d.texte),
                        noyau::score::SANCTION_RETRAIT,
                        noyau::score::SANCTION_PARRAIN
                    ),
                    Choix::Modifier(t) => format!(
                        "{a} doit modifier son post (« {t} »). Il reste caché jusque-là (−{} points).",
                        noyau::score::SANCTION_MODIFICATION
                    ),
                };
                self.noter(
                    GenreEvenement::Moderation,
                    format!(
                        "Décision d'un jury de {} personnes, vérifiable par tous : {quoi} Elle circule avec la synchronisation, sans jamais nommer qui a signalé.",
                        d.jures
                    ),
                );
            }
        }
    }
}
