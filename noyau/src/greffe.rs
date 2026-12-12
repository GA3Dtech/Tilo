//! The jury, device side (security brief P1-1): report, draw, sealed mail, verdicts, decision
//! and its effects. Structures and checks are in `jury.rs`, sealing in `courrier.rs`.
//!
//! - **Reporter = clerk.** `signaler` hides the post for me only, draws the jury from the
//!   evidence I hold, and sends each juror a sealed convocation along a route of meetings.
//! - **Juror.** A convocation becomes a case to judge (`dossiers_a_juger`); `juger` signs a
//!   verdict and sends it back along the reversed route.
//! - **Clerk again.** `entretenir_jury` (run after every sync) calls an alternate when a juror
//!   stays silent 72 h, closes a case "not judged" after 7 days, assembles the decision once a
//!   majority agrees and publishes it after a random delay (0–12 h), so the first carrier does
//!   not betray the reporter. It also hands the decision to the jurors, who carry it too.
//! - **Everyone.** A decision travels with the sync (`Reponse::Contenu.decisions`): about the
//!   author and the author's contacts, from whoever holds it. Each device verifies it, and if
//!   it is not contested applies it: post removed everywhere (and its relays), or hidden until
//!   edited; penalties count in the observed score (`score.rs`).

use std::collections::{BTreeMap, BTreeSet};

use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::courrier::{sceller, Courrier};
use crate::depot::Statut;
use crate::jury::{
    id_court, id_dossier, omis, rang, tirer, Choix, Contestation, Decision, DossierPublic, Graphe, Jure, Motif,
    Signalement, Verdict,
};
use crate::limites::*;
use crate::score::{Palier, SANCTION_MODIFICATION, SANCTION_PARRAIN, SANCTION_RETRAIT};
use crate::{maintenant_ms, CleAuteur, Compte, Erreur, Post, Resultat};

const PREFIXE_DECISION: &str = "decision:";
const PREFIXE_CONTESTATION: &str = "contestation:";
const PREFIXE_GREFFE: &str = "greffe:";
const PREFIXE_JURE: &str = "jure:";
const PREFIXE_SIGNALE: &str = "signale:";
const PREFIXE_MASQUE_JURY: &str = "masque_jury:";
const PREFIXE_REFUSE: &str = "refuse:";
const PREFIXE_REFUS_RECUS: &str = "refus_recus:";
const REGLAGE_SORTANT: &str = "courrier_sortant";
const REGLAGE_VU: &str = "courrier_vu";
const REGLAGE_QUOTA: &str = "courrier_quota";
const REGLAGE_SIGNALEMENTS_VUS: &str = "signalements_vus";
const JOUR_MS: u64 = 24 * 3600 * 1000;
const SEMAINE_MS: u64 = 7 * JOUR_MS;

/// What travels in a sealed envelope.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum CorpsCourrier {
    /// To a juror: the signed report, the public case, and the route back to the clerk.
    Convocation {
        signalement: Signalement,
        dossier: DossierPublic,
        retour: Vec<CleAuteur>,
    },
    Verdict(Verdict),
    Decision(Decision),
}

/// What happened to my report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueSignalement {
    /// A jury of this size was convened; the post is hidden for me meanwhile.
    JuryConvoque { taille: usize },
    /// Not enough independent people around the author: hidden for me only, nobody judged.
    PasDeJury,
    /// I already reported it: still hidden for me.
    DejaEnCours,
    /// Already judged: not judged again, hidden for me only.
    DejaJuge(Choix),
}

/// A case I opened, as my screen shows it (never shown to anyone else).
#[derive(Clone, Debug, PartialEq)]
pub struct SuiviSignalement {
    pub dossier: [u8; 32],
    pub post: Post,
    pub motif: Motif,
    pub taille: usize,
    pub verdicts: usize,
    pub ouvert_le: u64,
    /// `Some` once decided.
    pub issue: Option<Choix>,
    /// Closed without a majority within 7 days.
    pub non_juge: bool,
}

/// A case I was drawn to judge. The reporter is never named.
#[derive(Clone, Debug, PartialEq)]
pub struct DossierAJuger {
    pub dossier: [u8; 32],
    pub post: Post,
    pub motif: Motif,
    pub precision: String,
    pub ouvert_le: u64,
    pub taille: usize,
    pub mon_choix: Option<Choix>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Appel {
    candidat: usize,
    appele_le: u64,
    remplace: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum EtatGreffe {
    EnCours,
    Decide {
        decision: Decision,
        publier_le: u64,
        publiee: bool,
    },
    NonJuge,
}

/// The clerk's file of a case (on the reporter's device only).
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Greffe {
    signalement: Signalement,
    ouvert_le: u64,
    taille: u8,
    candidats: Vec<Jure>,
    routes: Vec<Option<Vec<CleAuteur>>>,
    ecartes: Vec<[u8; 32]>,
    appels: Vec<Appel>,
    verdicts: Vec<Verdict>,
    etat: EtatGreffe,
}

impl Greffe {
    fn id(&self) -> [u8; 32] {
        self.signalement.dossier()
    }

    fn dossier_public(&self) -> DossierPublic {
        let graine = self.id();
        let mut indices: Vec<usize> = self.appels.iter().map(|a| a.candidat).collect();
        indices.sort_unstable();
        let jury: Vec<Jure> = indices.iter().map(|i| self.candidats[*i].clone()).collect();
        let rang_max = jury.iter().map(|j| rang(&graine, &j.cle)).max().unwrap_or([0; 32]);
        DossierPublic {
            post: self.signalement.contenu.post.clone(),
            motif: self.signalement.contenu.motif,
            ouvert_le: self.ouvert_le,
            taille: self.taille,
            ecartes: self.ecartes.iter().filter(|r| **r < rang_max).count().min(255) as u8,
            rang_max,
            jury,
        }
    }

    /// The outcome with a majority, if any.
    fn majorite(&self) -> Option<Choix> {
        let majorite = self.taille as usize / 2 + 1;
        self.verdicts.iter().find_map(|v| {
            let n = self
                .verdicts
                .iter()
                .filter(|w| w.contenu.choix.meme_issue(&v.contenu.choix))
                .count();
            (n >= majorite).then(|| v.contenu.choix.clone())
        })
    }
}

/// A case held by a juror.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct DossierJure {
    signalement: Signalement,
    dossier: DossierPublic,
    retours: Vec<Vec<CleAuteur>>,
    recu_le: u64,
    mon_verdict: Option<Verdict>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DecisionDetenue {
    decision: Decision,
    contestee: bool,
}

fn hex(id: &[u8; 32]) -> String {
    data_encoding::HEXLOWER.encode(id)
}

impl Compte {
    // --- Small stores ---

    fn lire<T: serde::de::DeserializeOwned>(&self, cle: &str) -> Resultat<Option<T>> {
        Ok(self.depot.reglage(cle)?.and_then(|b| postcard::from_bytes(&b).ok()))
    }

    fn ecrire<T: Serialize>(&mut self, cle: &str, valeur: &T) -> Resultat<()> {
        self.depot.definir_reglage(cle, Some(&postcard::to_stdvec(valeur)?))
    }

    fn tous<T: serde::de::DeserializeOwned>(&self, prefixe: &str) -> Resultat<Vec<T>> {
        Ok(self
            .depot
            .reglages(prefixe)?
            .into_iter()
            .filter_map(|(_, b)| postcard::from_bytes(&b).ok())
            .collect())
    }

    // --- The graph I know ---

    /// Meetings and sponsorships I hold: my contacts, and every bundle I keep.
    pub fn graphe(&self) -> Resultat<Graphe> {
        let mut g = Graphe::default();
        let moi = self.cle();
        for c in self.depot.contacts()? {
            if let Some(r) = &c.rencontre {
                g.ajouter_rencontre(r);
            }
            for p in &c.parrainages {
                g.ajouter_parrainage(p.contenu.parrain, c.cle);
            }
        }
        for p in self.depot.parrainages_recus()? {
            g.ajouter_parrainage(p.contenu.parrain, moi);
        }
        for a in self.toutes_attestations()?.values() {
            for r in &a.rencontres {
                g.ajouter_rencontre(r);
            }
            for p in &a.parrainages {
                g.ajouter_parrainage(p.contenu.parrain, a.auteur);
            }
        }
        Ok(g)
    }

    /// Bundles to ask an author's device for: people one and two meetings away from the
    /// author, that I do not hold (or hold for more than a week).
    pub(crate) fn attestations_a_demander(&self, auteur: &CleAuteur) -> Resultat<Vec<CleAuteur>> {
        let g = self.graphe()?;
        let moi = self.cle();
        let contacts: BTreeSet<CleAuteur> = self.depot.contacts()?.into_iter().map(|c| c.cle).collect();
        let mut voulues = BTreeSet::new();
        for x in g.voisins(auteur) {
            voulues.insert(x);
            voulues.extend(g.voisins(&x));
        }
        let maintenant = maintenant_ms();
        let mut liste = vec![];
        for k in voulues {
            if k == moi || k == *auteur || contacts.contains(&k) {
                continue;
            }
            let fraiche = self
                .attestations_de(&k)?
                .is_some_and(|(_, t)| maintenant.saturating_sub(t) < ATTESTATIONS_RAFRAICHIR_MS);
            if !fraiche {
                liste.push(k);
            }
            if liste.len() >= ATTESTATIONS_DEMANDEES_MAX {
                break;
            }
        }
        Ok(liste)
    }

    // --- Reporting (the clerk) ---

    /// Is this post (by its original's id) hidden for me because I reported it?
    pub fn signale_par_moi(&self, racine_id: &str) -> Resultat<bool> {
        Ok(self.depot.reglage(&format!("{PREFIXE_SIGNALE}{racine_id}"))?.is_some())
    }

    /// Original posts hidden for me: reported by me, or removed / to edit by a jury.
    pub(crate) fn racines_masquees(&self) -> Resultat<BTreeSet<String>> {
        let mut ids = BTreeSet::new();
        for prefixe in [PREFIXE_SIGNALE, PREFIXE_MASQUE_JURY] {
            for (cle, _) in self.depot.reglages(prefixe)? {
                ids.insert(cle[prefixe.len()..].to_string());
            }
        }
        Ok(ids)
    }

    /// Original posts removed or waiting for an edit by a jury.
    pub(crate) fn racines_jugees(&self) -> Resultat<Vec<String>> {
        Ok(self
            .depot
            .reglages(PREFIXE_MASQUE_JURY)?
            .into_iter()
            .map(|(cle, _)| cle[PREFIXE_MASQUE_JURY.len()..].to_string())
            .collect())
    }

    /// Reports a post I received. It is hidden for me at once (never suspended for others: a
    /// single report must not silence anyone) and, if enough independent people live around
    /// its author, a jury is drawn and convened by sealed mail.
    pub fn signaler(&mut self, post_id: &str, motif: Motif, precision: &str) -> Resultat<IssueSignalement> {
        let post = self
            .depot
            .post(post_id)?
            .ok_or_else(|| Erreur::Refus("post introuvable".into()))?;
        let racine = post.racine().clone();
        let auteur = racine.contenu.auteur;
        let moi = self.cle();
        if auteur == moi {
            return Err(Erreur::Refus("on ne signale pas son propre post".into()));
        }
        let rid = racine.id();
        let maintenant = maintenant_ms();
        self.ecrire(&format!("{PREFIXE_SIGNALE}{rid}"), &maintenant)?;
        let dossier = id_dossier(&rid);
        if let Some(d) = self.decision(&dossier)? {
            return Ok(IssueSignalement::DejaJuge(d.issue));
        }
        if self.lire::<Greffe>(&format!("{PREFIXE_GREFFE}{}", hex(&dossier)))?.is_some() {
            return Ok(IssueSignalement::DejaEnCours);
        }
        let signalement = Signalement::creer(&self.identite, &racine, motif, precision, maintenant)?;
        let graphe = self.graphe()?;
        let (deux, trois) = graphe.a_distance(&auteur);
        let exclus = graphe.exclus(&auteur);
        let mut mes_proches = graphe.parrains_de(&moi);
        mes_proches.extend(graphe.filleuls_de(&moi));
        mes_proches.insert(moi);
        let ecarter = |j: &Jure| {
            mes_proches.contains(&j.cle)
                || self
                    .score_observe(&j.cle)
                    .map(|s| s.palier() == Palier::Sursis || s.bloque())
                    .unwrap_or(false)
                || graphe.route(&moi, &j.cle, &auteur).is_none()
        };
        let Some(tirage) = tirer(&dossier, &deux, &trois, &exclus, &ecarter) else {
            return Ok(IssueSignalement::PasDeJury);
        };
        if tirage.ecartes_sous(&tirage.rang_max(&dossier, tirage.taille)) > JURY_ECARTES_MAX {
            return Ok(IssueSignalement::PasDeJury);
        }
        let routes = tirage
            .candidats
            .iter()
            .map(|j| graphe.route(&moi, &j.cle, &auteur))
            .collect();
        let mut greffe = Greffe {
            signalement,
            ouvert_le: maintenant,
            taille: tirage.taille as u8,
            candidats: tirage.candidats,
            routes,
            ecartes: tirage.ecartes,
            appels: vec![],
            verdicts: vec![],
            etat: EtatGreffe::EnCours,
        };
        for i in 0..tirage.taille {
            greffe.appels.push(Appel {
                candidat: i,
                appele_le: maintenant,
                remplace: false,
            });
        }
        for i in 0..tirage.taille {
            self.convoquer(&greffe, i)?;
        }
        self.ecrire(&format!("{PREFIXE_GREFFE}{}", hex(&dossier)), &greffe)?;
        Ok(IssueSignalement::JuryConvoque { taille: tirage.taille })
    }

    fn convoquer(&mut self, greffe: &Greffe, candidat: usize) -> Resultat<()> {
        let Some(route) = greffe.routes[candidat].clone() else {
            return Ok(());
        };
        let mut retour: Vec<CleAuteur> = route.iter().rev().skip(1).copied().collect();
        retour.push(self.cle());
        let corps = CorpsCourrier::Convocation {
            signalement: greffe.signalement.clone(),
            dossier: greffe.dossier_public(),
            retour,
        };
        self.envoyer_courrier(route, &corps)
    }

    /// The cases I opened, for my own screen.
    pub fn mes_signalements(&self) -> Resultat<Vec<SuiviSignalement>> {
        let mut liste: Vec<SuiviSignalement> = self
            .tous::<Greffe>(PREFIXE_GREFFE)?
            .into_iter()
            .map(|g| SuiviSignalement {
                dossier: g.id(),
                post: g.signalement.contenu.post.clone(),
                motif: g.signalement.contenu.motif,
                taille: g.taille as usize,
                verdicts: g.verdicts.len(),
                ouvert_le: g.ouvert_le,
                issue: match &g.etat {
                    EtatGreffe::Decide { decision, .. } => Some(decision.issue.clone()),
                    _ => None,
                },
                non_juge: matches!(g.etat, EtatGreffe::NonJuge),
            })
            .collect();
        liste.sort_by_key(|s| std::cmp::Reverse(s.ouvert_le));
        Ok(liste)
    }

    // --- Judging (the juror) ---

    /// The cases I was drawn to judge, still open (no decision held, less than 7 days old).
    pub fn dossiers_a_juger(&self) -> Resultat<Vec<DossierAJuger>> {
        let maintenant = maintenant_ms();
        let mut liste = vec![];
        for d in self.tous::<DossierJure>(PREFIXE_JURE)? {
            let id = d.dossier.id();
            if self.decision(&id)?.is_some() || maintenant > d.dossier.ouvert_le + DELAI_DOSSIER_MS {
                continue;
            }
            liste.push(DossierAJuger {
                dossier: id,
                post: d.dossier.post.clone(),
                motif: d.dossier.motif,
                precision: d.signalement.contenu.precision.clone(),
                ouvert_le: d.dossier.ouvert_le,
                taille: d.dossier.taille as usize,
                mon_choix: d.mon_verdict.map(|v| v.contenu.choix),
            });
        }
        liste.sort_by_key(|d| d.ouvert_le);
        Ok(liste)
    }

    /// Signs my verdict and sends it back to the clerk(s) of the case.
    pub fn juger(&mut self, dossier: &[u8; 32], choix: Choix) -> Resultat<()> {
        let cle = format!("{PREFIXE_JURE}{}", hex(dossier));
        let mut d: DossierJure = self
            .lire(&cle)?
            .ok_or_else(|| Erreur::Refus("vous n'êtes pas juré·e de ce dossier".into()))?;
        if self.decision(dossier)?.is_some() {
            return Err(Erreur::Refus("ce dossier est déjà tranché".into()));
        }
        if maintenant_ms() > d.dossier.ouvert_le + DELAI_DOSSIER_MS {
            return Err(Erreur::Refus("ce dossier est clos".into()));
        }
        let verdict = Verdict::creer(&self.identite, *dossier, choix, maintenant_ms())?;
        for retour in d.retours.clone() {
            self.envoyer_courrier(retour, &CorpsCourrier::Verdict(verdict.clone()))?;
        }
        d.mon_verdict = Some(verdict);
        self.ecrire(&cle, &d)
    }

    fn recevoir_convocation(
        &mut self,
        signalement: Signalement,
        dossier: DossierPublic,
        retour: Vec<CleAuteur>,
    ) -> Resultat<()> {
        let moi = self.cle();
        if signalement.verifier().is_err()
            || dossier.verifier().is_err()
            || signalement.contenu.post != dossier.post
            || !dossier.jury.iter().any(|j| j.cle == moi)
            || retour.is_empty()
            || retour.len() > ROUTE_MAX
        {
            return Ok(());
        }
        let id = dossier.id();
        let cle = format!("{PREFIXE_JURE}{}", hex(&id));
        if let Some(mut d) = self.lire::<DossierJure>(&cle)? {
            // Another reporter of the same post: answer them too.
            if !d.retours.contains(&retour) {
                d.retours.push(retour.clone());
                if let Some(v) = d.mon_verdict.clone() {
                    self.envoyer_courrier(retour, &CorpsCourrier::Verdict(v))?;
                }
                self.ecrire(&cle, &d)?;
            }
            return Ok(());
        }
        // Anti-spam: reports per reporter per week, open cases at once.
        let maintenant = maintenant_ms();
        let mut vus: Vec<(CleAuteur, u64)> = self.lire(REGLAGE_SIGNALEMENTS_VUS)?.unwrap_or_default();
        vus.retain(|(_, t)| maintenant.saturating_sub(*t) < SEMAINE_MS);
        let signaleur = signalement.contenu.signaleur;
        if vus.iter().filter(|(k, _)| *k == signaleur).count() >= SIGNALEMENTS_PAR_SEMAINE
            || self.dossiers_a_juger()?.iter().filter(|d| d.mon_choix.is_none()).count() >= DOSSIERS_OUVERTS_PAR_JURE
        {
            return Ok(());
        }
        vus.push((signaleur, maintenant));
        self.ecrire(REGLAGE_SIGNALEMENTS_VUS, &vus)?;
        let d = DossierJure {
            signalement,
            dossier,
            retours: vec![retour],
            recu_le: maintenant,
            mon_verdict: None,
        };
        self.ecrire(&cle, &d)
    }

    fn recevoir_verdict(&mut self, verdict: Verdict) -> Resultat<()> {
        let cle = format!("{PREFIXE_GREFFE}{}", hex(&verdict.contenu.dossier));
        let Some(mut g) = self.lire::<Greffe>(&cle)? else {
            return Ok(());
        };
        let appele = g
            .appels
            .iter()
            .any(|a| g.candidats[a.candidat].cle == verdict.contenu.jure);
        if verdict.verifier().is_err()
            || !appele
            || !matches!(g.etat, EtatGreffe::EnCours)
            || g.verdicts.iter().any(|v| v.contenu.jure == verdict.contenu.jure)
        {
            return Ok(());
        }
        g.verdicts.push(verdict);
        self.ecrire(&cle, &g)
    }

    // --- The clerk's routine ---

    /// Run after each sync: alternates, timeouts, decisions, publication, mail clean-up.
    /// Returns the number of decisions published.
    pub fn entretenir_jury(&mut self) -> Resultat<usize> {
        let maintenant = maintenant_ms();
        let mut publiees = 0;
        for (cle, brut) in self.depot.reglages(PREFIXE_GREFFE)? {
            let Ok(mut g) = postcard::from_bytes::<Greffe>(&brut) else {
                continue;
            };
            let avant = postcard::to_stdvec(&g)?;
            if matches!(g.etat, EtatGreffe::EnCours) {
                if let Some(issue) = g.majorite() {
                    let decision = Decision {
                        dossier: g.dossier_public(),
                        verdicts: g.verdicts.clone(),
                        issue,
                    };
                    let delai = rand::thread_rng().gen_range(0..=DELAI_PUBLICATION_DECISION_MAX_MS);
                    g.etat = EtatGreffe::Decide {
                        decision,
                        publier_le: maintenant + delai,
                        publiee: false,
                    };
                } else if maintenant > g.ouvert_le + DELAI_DOSSIER_MS {
                    g.etat = EtatGreffe::NonJuge;
                } else {
                    // Silent jurors: the next alternate.
                    for i in 0..g.appels.len() {
                        let a = &g.appels[i];
                        let jure = g.candidats[a.candidat].cle;
                        let a_vote = g.verdicts.iter().any(|v| v.contenu.jure == jure);
                        if a.remplace || a_vote || maintenant < a.appele_le + DELAI_JURE_MS {
                            continue;
                        }
                        g.appels[i].remplace = true;
                        let suivant = (0..g.candidats.len())
                            .find(|c| !g.appels.iter().any(|a| a.candidat == *c) && g.routes[*c].is_some());
                        if let Some(c) = suivant {
                            g.appels.push(Appel {
                                candidat: c,
                                appele_le: maintenant,
                                remplace: false,
                            });
                            if g.dossier_public().ecartes <= JURY_ECARTES_MAX {
                                self.convoquer(&g, c)?;
                            } else {
                                g.appels.pop();
                            }
                        }
                    }
                }
            }
            if let EtatGreffe::Decide {
                decision,
                publier_le,
                publiee,
            } = &mut g.etat
            {
                if !*publiee && maintenant >= *publier_le {
                    *publiee = true;
                    let decision = decision.clone();
                    self.recevoir_decision(decision.clone())?;
                    for a in g.appels.clone() {
                        if let Some(route) = g.routes[a.candidat].clone() {
                            self.envoyer_courrier(route, &CorpsCourrier::Decision(decision.clone()))?;
                        }
                    }
                    publiees += 1;
                }
            }
            if postcard::to_stdvec(&g)? != avant {
                self.ecrire(&cle, &g)?;
            }
        }
        // Mail: expired envelopes and old receipts.
        let mut sortant: Vec<Courrier> = self.lire(REGLAGE_SORTANT)?.unwrap_or_default();
        let n = sortant.len();
        sortant.retain(|c| c.expire_le > maintenant);
        if sortant.len() != n {
            self.ecrire(REGLAGE_SORTANT, &sortant)?;
        }
        Ok(publiees)
    }

    // --- Decisions (everyone) ---

    /// The decision I hold for this case.
    pub fn decision(&self, dossier: &[u8; 32]) -> Resultat<Option<Decision>> {
        Ok(self
            .lire::<DecisionDetenue>(&format!("{PREFIXE_DECISION}{}", hex(dossier)))?
            .map(|d| d.decision))
    }

    /// Every decision I hold, with whether I consider it contested.
    pub fn decisions(&self) -> Resultat<Vec<(Decision, bool)>> {
        Ok(self
            .tous::<DecisionDetenue>(PREFIXE_DECISION)?
            .into_iter()
            .map(|d| (d.decision, d.contestee))
            .collect())
    }

    /// Decisions about my own posts.
    pub fn decisions_sur_moi(&self) -> Resultat<Vec<(Decision, bool)>> {
        let moi = self.cle();
        let mut l: Vec<(Decision, bool)> = self.decisions()?.into_iter().filter(|(d, _)| d.sujet() == moi).collect();
        l.sort_by_key(|(d, _)| std::cmp::Reverse(d.date()));
        Ok(l)
    }

    /// Is this decision contested in my eyes (a valid contestation, or an eligible key I know
    /// of left out beyond what the clerk declared)?
    fn evaluer_contestation(&self, d: &Decision, graphe: &Graphe) -> Resultat<bool> {
        if let Some(c) = self.lire::<Contestation>(&format!("{PREFIXE_CONTESTATION}{}", hex(&d.id())))? {
            if c.verifier(d, &graphe.exclus(&d.sujet())).is_ok() {
                return Ok(true);
            }
        }
        Ok(omis(d, graphe).len() > d.dossier.ecartes as usize)
    }

    /// Verifies and keeps a decision; applies it if I do not contest it.
    /// Returns `true` if it is new to me.
    pub fn recevoir_decision(&mut self, decision: Decision) -> Resultat<bool> {
        let maintenant = maintenant_ms();
        if decision.date().saturating_add(DECISION_DUREE_MS) < maintenant
            || decision.date() > maintenant + AVANCE_FUTUR_MAX_MS
        {
            return Ok(false);
        }
        let cle = format!("{PREFIXE_DECISION}{}", hex(&decision.id()));
        if self.depot.reglage(&cle)?.is_some() || decision.verifier().is_err() {
            return Ok(false);
        }
        let graphe = self.graphe()?;
        // Exclusions, against what I know: a met contact or a circle member never judges.
        let exclus = graphe.exclus(&decision.sujet());
        if decision.dossier.jury.iter().any(|j| exclus.contains(&j.cle)) {
            return Ok(false);
        }
        let contestee = self.evaluer_contestation(&decision, &graphe)?;
        self.ecrire(
            &cle,
            &DecisionDetenue {
                decision: decision.clone(),
                contestee,
            },
        )?;
        if !contestee {
            self.appliquer_decision(&decision)?;
        }
        Ok(true)
    }

    fn appliquer_decision(&mut self, d: &Decision) -> Resultat<()> {
        let rid = d.post_id();
        let sujet = d.sujet();
        let moi = self.cle();
        let masque = format!("{PREFIXE_MASQUE_JURY}{rid}");
        match &d.issue {
            Choix::Maintenir => {}
            Choix::Retirer => {
                self.ecrire(&masque, &d.date())?;
                // The post and every relay of it, even if the author's manifest still lists it.
                for p in self.depot.posts(usize::MAX)? {
                    if p.racine().id() == rid {
                        let id = p.id();
                        self.depot.supprimer_post(&id)?;
                        if p.contenu.auteur == moi {
                            self.depot.definir_statut(&id, None)?;
                        }
                    }
                }
                self.maintenir_relais()?;
                if sujet == moi {
                    self.sanctionner("post retiré par un jury", SANCTION_RETRAIT)?;
                } else if self
                    .parrainages_connus(&sujet)?
                    .iter()
                    .any(|p| p.contenu.parrain == moi)
                {
                    self.sanctionner("post retiré de votre filleul·e par un jury", SANCTION_PARRAIN)?;
                }
            }
            Choix::Modifier(_) => {
                self.ecrire(&masque, &d.date())?;
                if sujet == moi {
                    if self.depot.post(&rid)?.is_some() {
                        self.depot.definir_statut(&rid, Some(Statut::Moderation))?;
                    }
                    self.sanctionner("modification demandée par un jury", SANCTION_MODIFICATION)?;
                }
            }
        }
        Ok(())
    }

    /// Penalties from the jury decisions I hold against this person (observed score).
    pub(crate) fn sanctions_observees(&self, cle: &CleAuteur) -> Resultat<Vec<(u64, i64)>> {
        let mut liste = vec![];
        for (d, contestee) in self.decisions()? {
            if contestee {
                continue;
            }
            let sujet = d.sujet();
            match d.issue {
                Choix::Retirer if sujet == *cle => liste.push((d.date(), -SANCTION_RETRAIT)),
                Choix::Modifier(_) if sujet == *cle => liste.push((d.date(), -SANCTION_MODIFICATION)),
                Choix::Retirer
                    if self
                        .parrainages_connus(&sujet)?
                        .iter()
                        .any(|p| p.contenu.parrain == *cle) =>
                {
                    liste.push((d.date(), -SANCTION_PARRAIN))
                }
                _ => {}
            }
        }
        Ok(liste)
    }

    /// As the author: contests a decision about my post when eligible people I know of were
    /// left out of the jury. The contestation travels with the decision and voids it.
    pub fn contester(&mut self, dossier: &[u8; 32]) -> Resultat<Contestation> {
        let d = self
            .decision(dossier)?
            .ok_or_else(|| Erreur::Refus("décision introuvable".into()))?;
        if d.sujet() != self.cle() {
            return Err(Erreur::Refus("seul l'auteur conteste une décision".into()));
        }
        let graphe = self.graphe()?;
        let c = Contestation::creer(&self.identite, *dossier, omis(&d, &graphe), maintenant_ms())?;
        c.verifier(&d, &graphe.exclus(&d.sujet()))?;
        self.recevoir_contestation(c.clone())?;
        Ok(c)
    }

    /// Keeps a valid contestation: the decision is no longer applied by me.
    pub fn recevoir_contestation(&mut self, c: Contestation) -> Resultat<bool> {
        let cle_d = format!("{PREFIXE_DECISION}{}", hex(&c.contenu.dossier));
        let Some(mut detenue) = self.lire::<DecisionDetenue>(&cle_d)? else {
            return Ok(false);
        };
        let cle_c = format!("{PREFIXE_CONTESTATION}{}", hex(&c.contenu.dossier));
        if self.depot.reglage(&cle_c)?.is_some() {
            return Ok(false);
        }
        let graphe = self.graphe()?;
        if c.verifier(&detenue.decision, &graphe.exclus(&detenue.decision.sujet())).is_err() {
            return Ok(false);
        }
        self.ecrire(&cle_c, &c)?;
        if !detenue.contestee {
            detenue.contestee = true;
            self.ecrire(&cle_d, &detenue)?;
            // Hidden by a decision now void: visible again (removed copies come back at the
            // next exchange with the author).
            self.depot
                .definir_reglage(&format!("{PREFIXE_MASQUE_JURY}{}", detenue.decision.post_id()), None)?;
        }
        Ok(true)
    }

    /// For the sync: decisions about me or my contacts that the requester lacks.
    pub(crate) fn decisions_a_transmettre(
        &self,
        connues: &[[u8; 8]],
    ) -> Resultat<(Vec<Decision>, Vec<Contestation>)> {
        let maintenant = maintenant_ms();
        let mut concernes: BTreeSet<CleAuteur> = self.depot.contacts()?.into_iter().map(|c| c.cle).collect();
        concernes.insert(self.cle());
        let mut decisions = vec![];
        let mut contestations = vec![];
        for (d, _) in self.decisions()? {
            if decisions.len() >= SYNCHRO_DECISIONS_MAX {
                break;
            }
            if !concernes.contains(&d.sujet())
                || connues.contains(&d.id_court())
                || d.date().saturating_add(DECISION_DUREE_MS) < maintenant
            {
                continue;
            }
            if let Some(c) = self.lire::<Contestation>(&format!("{PREFIXE_CONTESTATION}{}", hex(&d.id())))? {
                contestations.push(c);
            }
            decisions.push(d);
        }
        Ok((decisions, contestations))
    }

    /// Short ids of the decisions I hold (sent in my requests).
    pub(crate) fn decisions_connues(&self) -> Resultat<Vec<[u8; 8]>> {
        Ok(self
            .depot
            .reglages(PREFIXE_DECISION)?
            .into_iter()
            .filter_map(|(k, _)| {
                let octets = data_encoding::HEXLOWER.decode(k[PREFIXE_DECISION.len()..].as_bytes()).ok()?;
                let id: [u8; 32] = octets.try_into().ok()?;
                Some(id_court(&id))
            })
            .collect())
    }

    // --- Sealed mail ---

    fn envoyer_courrier(&mut self, route: Vec<CleAuteur>, corps: &CorpsCourrier) -> Resultat<()> {
        let Some(destinataire) = route.last().copied() else {
            return Ok(());
        };
        let mut id = [0u8; 16];
        rand::thread_rng().fill(&mut id);
        let courrier = Courrier {
            id,
            route,
            expire_le: maintenant_ms() + COURRIER_DUREE_MS,
            scelle: sceller(&destinataire, &postcard::to_stdvec(corps)?)?,
        };
        let mut sortant: Vec<Courrier> = self.lire(REGLAGE_SORTANT)?.unwrap_or_default();
        sortant.push(courrier);
        self.ecrire(REGLAGE_SORTANT, &sortant)
    }

    /// Envelopes waiting for this requester (it is their next hop).
    pub(crate) fn courrier_a_remettre(&self, demandeur: &CleAuteur, recus: &[[u8; 16]]) -> Resultat<Vec<Courrier>> {
        let maintenant = maintenant_ms();
        let sortant: Vec<Courrier> = self.lire(REGLAGE_SORTANT)?.unwrap_or_default();
        let mut liste = vec![];
        let mut octets = 0;
        for c in sortant {
            if c.route.first() != Some(demandeur) || c.expire_le <= maintenant || recus.contains(&c.id) {
                continue;
            }
            let taille = c.octets();
            if liste.len() >= SYNCHRO_COURRIER_MAX || octets + taille > SYNCHRO_COURRIER_MAX_OCTETS {
                break;
            }
            octets += taille;
            liste.push(c);
        }
        Ok(liste)
    }

    /// Ids of the envelopes I received in the last week (sent in my requests).
    pub(crate) fn courrier_recu(&self) -> Resultat<Vec<[u8; 16]>> {
        let vus: Vec<([u8; 16], u64)> = self.lire(REGLAGE_VU)?.unwrap_or_default();
        Ok(vus.iter().rev().take(64).map(|(id, _)| *id).collect())
    }

    /// Envelopes handed to me by contact `de`: open those for me, forward the others.
    pub(crate) fn recevoir_courrier(&mut self, de: &CleAuteur, courrier: Vec<Courrier>) -> Resultat<usize> {
        if courrier.is_empty() {
            return Ok(0);
        }
        let maintenant = maintenant_ms();
        let moi = self.cle();
        let mut vus: Vec<([u8; 16], u64)> = self.lire(REGLAGE_VU)?.unwrap_or_default();
        vus.retain(|(_, t)| maintenant.saturating_sub(*t) < COURRIER_DUREE_MS);
        let mut quotas: BTreeMap<CleAuteur, (u64, usize)> = self.lire(REGLAGE_QUOTA)?.unwrap_or_default();
        let jour = maintenant / JOUR_MS;
        let mut ouverts = 0;
        for mut c in courrier {
            if c.expire_le <= maintenant
                || c.expire_le > maintenant + COURRIER_DUREE_MS
                || c.route.len() > ROUTE_MAX
                || vus.iter().any(|(id, _)| *id == c.id)
                || c.route.first() != Some(&moi)
            {
                continue;
            }
            vus.push((c.id, maintenant));
            c.route.remove(0);
            match c.route.first().copied() {
                None => {
                    let Ok(clair) = self.identite.desceller(&c.scelle) else {
                        continue;
                    };
                    let Ok(corps) = postcard::from_bytes::<CorpsCourrier>(&clair) else {
                        continue;
                    };
                    ouverts += 1;
                    match corps {
                        CorpsCourrier::Convocation {
                            signalement,
                            dossier,
                            retour,
                        } => self.recevoir_convocation(signalement, dossier, retour)?,
                        CorpsCourrier::Verdict(v) => self.recevoir_verdict(v)?,
                        CorpsCourrier::Decision(d) => {
                            self.recevoir_decision(d)?;
                        }
                    }
                }
                Some(suivant) => {
                    // Forward only to a contact, within the quota of the contact who gave it.
                    let quota = quotas.entry(*de).or_insert((jour, 0));
                    if quota.0 != jour {
                        *quota = (jour, 0);
                    }
                    if quota.1 >= COURRIER_PAR_CONTACT_JOUR || !self.est_contact(&suivant)? {
                        continue;
                    }
                    quota.1 += 1;
                    let mut sortant: Vec<Courrier> = self.lire(REGLAGE_SORTANT)?.unwrap_or_default();
                    sortant.push(c);
                    self.ecrire(REGLAGE_SORTANT, &sortant)?;
                }
            }
        }
        self.ecrire(REGLAGE_VU, &vus)?;
        self.ecrire(REGLAGE_QUOTA, &quotas)?;
        Ok(ouverts)
    }

    // --- Refusals for tier reasons (P0-5 feedback) ---

    /// Ids of `auteur`'s posts I refused for tier or quota reasons in the last day.
    pub(crate) fn refuses_de(&self, auteur: &CleAuteur) -> Resultat<Vec<String>> {
        let maintenant = maintenant_ms();
        let liste: Vec<(String, u64)> = self
            .lire(&format!("{PREFIXE_REFUSE}{}", auteur.hex()))?
            .unwrap_or_default();
        Ok(liste
            .into_iter()
            .filter(|(_, t)| maintenant.saturating_sub(*t) < REFUS_RETENTION_MS)
            .map(|(id, _)| id)
            .take(SYNCHRO_REFUS_MAX)
            .collect())
    }

    pub(crate) fn noter_refus(&mut self, auteur: &CleAuteur, id: &str) -> Resultat<()> {
        let maintenant = maintenant_ms();
        let cle = format!("{PREFIXE_REFUSE}{}", auteur.hex());
        let mut liste: Vec<(String, u64)> = self.lire(&cle)?.unwrap_or_default();
        liste.retain(|(i, t)| i != id && maintenant.saturating_sub(*t) < REFUS_RETENTION_MS);
        liste.push((id.to_string(), maintenant));
        if liste.len() > SYNCHRO_REFUS_MAX {
            liste.remove(0);
        }
        self.ecrire(&cle, &liste)
    }

    /// A contact tells me it refused some of my posts (tier or quota in its eyes).
    pub(crate) fn recevoir_refus(&mut self, de: &CleAuteur, ids: Vec<String>) -> Resultat<()> {
        for id in ids {
            if self.depot.post(&id)?.is_none_or(|p| p.contenu.auteur != self.cle()) {
                continue;
            }
            let cle = format!("{PREFIXE_REFUS_RECUS}{id}");
            let mut qui: Vec<CleAuteur> = self.lire(&cle)?.unwrap_or_default();
            if !qui.contains(de) {
                qui.push(*de);
                self.ecrire(&cle, &qui)?;
            }
        }
        Ok(())
    }

    /// How many contacts told me they did not accept this post of mine (tier or quota).
    pub fn refus_de(&self, post_id: &str) -> Resultat<usize> {
        Ok(self
            .lire::<Vec<CleAuteur>>(&format!("{PREFIXE_REFUS_RECUS}{post_id}"))?
            .map(|v| v.len())
            .unwrap_or(0))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Audience, StockageMemoire};

    pub(crate) const T0: u64 = 1_800_000_000_000;

    pub(crate) fn comptes(n: usize) -> Vec<Compte> {
        (0..n)
            .map(|i| Compte::creer(Box::new(StockageMemoire::nouveau()), &format!("P{i}"), 46.5, 6.6).unwrap())
            .collect()
    }

    pub(crate) fn deux(v: &mut [Compte], a: usize, b: usize) -> (&mut Compte, &mut Compte) {
        assert_ne!(a, b);
        if a < b {
            let (g, d) = v.split_at_mut(b);
            (&mut g[a], &mut d[0])
        } else {
            let (g, d) = v.split_at_mut(a);
            (&mut d[0], &mut g[b])
        }
    }

    pub(crate) fn rencontrer(v: &mut [Compte], a: usize, b: usize) {
        let (x, y) = deux(v, a, b);
        crate::rencontre::se_rencontrer(x, y).unwrap();
    }

    pub(crate) fn synchro(v: &mut [Compte], lecteur: usize, auteur: usize) -> Resultat<crate::Bilan> {
        let (l, a) = deux(v, lecteur, auteur);
        let demande = l.demande(a.cle(), b"s", b"c")?;
        let reponse = a.repondre(&demande, b"s", b"c");
        l.integrer(a.cle(), reponse)
    }

    /// Everyone syncs with each of their contacts.
    pub(crate) fn tour(v: &mut [Compte]) {
        for i in 0..v.len() {
            for j in 0..v.len() {
                if i != j && v[i].est_contact(&v[j].cle()).unwrap() {
                    let _ = synchro(v, i, j);
                }
            }
        }
    }

    /// 0 author, 1 reporter, 2–4 the author's friends (the reporter knows them too),
    /// 5–13 three people around each friend, 14 a contact of the author only.
    fn village() -> Vec<Compte> {
        crate::regler_heure_simulee(Some(T0));
        let mut v = comptes(15);
        for x in [1, 2, 3, 4, 14] {
            rencontrer(&mut v, 0, x);
        }
        for x in [2, 3, 4] {
            rencontrer(&mut v, 1, x);
        }
        for (i, x) in [2, 3, 4].into_iter().enumerate() {
            for k in 0..3 {
                rencontrer(&mut v, x, 5 + i * 3 + k);
            }
        }
        v
    }

    fn jures(v: &[Compte]) -> Vec<usize> {
        (0..v.len())
            .filter(|&i| !v[i].dossiers_a_juger().unwrap().is_empty())
            .collect()
    }

    #[test]
    fn un_jury_tire_au_sort_juge_et_la_decision_circule() {
        let mut v = village();
        let post = v[0]
            .publier("Les gens du quartier nord sont tous des voleurs.", None, true, Audience::tous())
            .unwrap();
        tour(&mut v);
        tour(&mut v);
        assert!(v[1].fil(10).unwrap().iter().any(|p| p.id() == post.id()));
        let issue = v[1].signaler(&post.id(), Motif::Haine, "vise tout un quartier").unwrap();
        assert_eq!(issue, IssueSignalement::JuryConvoque { taille: 5 });
        assert!(v[1].fil(10).unwrap().is_empty(), "hidden for the reporter");
        tour(&mut v);
        assert!(
            v[14].fil(10).unwrap().iter().any(|p| p.id() == post.id()),
            "not suspended for anyone else"
        );
        assert_eq!(
            v[1].signaler(&post.id(), Motif::Haine, "").unwrap(),
            IssueSignalement::DejaEnCours
        );
        // Two hops of mail: reporter → friend → juror.
        tour(&mut v);
        tour(&mut v);
        let j = jures(&v);
        assert_eq!(j.len(), 5, "five jurors convened");
        assert!(j.iter().all(|i| (5..14).contains(i)), "never the author's friends: {j:?}");
        let dossier = v[j[0]].dossiers_a_juger().unwrap()[0].clone();
        assert_eq!(dossier.precision, "vise tout un quartier");
        for &i in &j[..3] {
            v[i].juger(&dossier.dossier, Choix::Retirer).unwrap();
        }
        for _ in 0..3 {
            tour(&mut v);
        }
        assert_eq!(v[1].mes_signalements().unwrap()[0].issue, Some(Choix::Retirer));
        // Published after a random delay of at most 12 h.
        crate::regler_heure_simulee(Some(T0 + 13 * 3600 * 1000));
        for _ in 0..3 {
            tour(&mut v);
        }
        // Contact 14 never syncs with the reporter, yet the decision reaches them.
        assert!(!v[14].est_contact(&v[1].cle()).unwrap());
        assert!(v[14].fil(10).unwrap().is_empty(), "removed everywhere");
        assert!(v[0].mes_posts().unwrap().is_empty(), "the author's device applies it too");
        assert_eq!(v[0].score().unwrap().sanctions.len(), 1);
        let observe = v[14].score_observe(&v[0].cle()).unwrap();
        assert_eq!(observe.sanctions, -SANCTION_RETRAIT);
        assert_eq!(v[0].decisions_sur_moi().unwrap().len(), 1);
        crate::regler_heure_simulee(None);
    }

    #[test]
    fn un_jure_silencieux_est_remplace_par_un_suppleant() {
        let mut v = village();
        let post = v[0].publier("Arnaque : envoyez 100 francs", None, true, Audience::tous()).unwrap();
        tour(&mut v);
        tour(&mut v);
        v[1].signaler(&post.id(), Motif::Arnaque, "").unwrap();
        for _ in 0..3 {
            tour(&mut v);
        }
        let j = jures(&v);
        let dossier = v[j[0]].dossiers_a_juger().unwrap()[0].dossier;
        for &i in &j[..2] {
            v[i].juger(&dossier, Choix::Modifier("Retirez l'appel aux dons".into())).unwrap();
        }
        crate::regler_heure_simulee(Some(T0 + 73 * 3600 * 1000));
        for _ in 0..3 {
            tour(&mut v);
        }
        let mut suppleants = jures(&v);
        suppleants.retain(|i| !j.contains(i));
        assert!(!suppleants.is_empty(), "alternates called after 72 h");
        v[suppleants[0]]
            .juger(&dossier, Choix::Modifier("Sans appel aux dons".into()))
            .unwrap();
        for _ in 0..3 {
            tour(&mut v);
        }
        crate::regler_heure_simulee(Some(T0 + 86 * 3600 * 1000));
        for _ in 0..3 {
            tour(&mut v);
        }
        let (d, contestee) = v[14].decisions().unwrap().pop().unwrap();
        assert!(!contestee);
        assert!(d.dossier.jury.len() > 5);
        assert!(matches!(d.issue, Choix::Modifier(_)));
        assert!(v[14].fil(10).unwrap().is_empty(), "hidden until edited");
        // The author edits: the new version comes back everywhere.
        assert!(v[0].suspendre(&post.id(), false).is_err());
        v[0].modifier(&post.id(), "Collecte pour la fête, au stand samedi.", None).unwrap();
        tour(&mut v);
        assert_eq!(v[14].fil(10).unwrap().len(), 1);
        crate::regler_heure_simulee(None);
    }

    #[test]
    fn trop_peu_de_gens_autour_pas_de_jury() {
        crate::regler_heure_simulee(Some(T0));
        let mut v = comptes(3);
        rencontrer(&mut v, 0, 1);
        rencontrer(&mut v, 0, 2);
        let post = v[0].publier("Bonjour", None, true, Audience::tous()).unwrap();
        tour(&mut v);
        assert_eq!(
            v[1].signaler(&post.id(), Motif::Autre, "").unwrap(),
            IssueSignalement::PasDeJury
        );
        assert!(v[1].fil(10).unwrap().is_empty(), "hidden for me only");
        tour(&mut v);
        assert_eq!(v[2].fil(10).unwrap().len(), 1);
        crate::regler_heure_simulee(None);
    }

    #[test]
    fn quota_de_courrier_par_contact() {
        crate::regler_heure_simulee(Some(T0));
        let mut v = comptes(3);
        rencontrer(&mut v, 0, 1);
        rencontrer(&mut v, 1, 2);
        let (moi, suivant) = (v[1].cle(), v[2].cle());
        let envois: Vec<Courrier> = (0..12)
            .map(|i| Courrier {
                id: [i as u8; 16],
                route: vec![moi, suivant],
                expire_le: T0 + 3600 * 1000,
                scelle: sceller(&suivant, b"x").unwrap(),
            })
            .collect();
        let de = v[0].cle();
        v[1].recevoir_courrier(&de, envois).unwrap();
        assert_eq!(
            v[1].courrier_a_remettre(&suivant, &[]).unwrap().len(),
            COURRIER_PAR_CONTACT_JOUR
        );
        crate::regler_heure_simulee(None);
    }
}
