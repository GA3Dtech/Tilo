//! Moderation by a random jury (security brief P1-1, `docs/design/jury.md`).
//!
//! A report is judged by people drawn at random around the author: keys at exactly two hops
//! through signed meetings (author — x — juror), excluding the author's met contacts, the
//! author's sponsorship circle and the reporter's own sponsors and sponsees. The draw seed is
//! the case id, derived from the post: the reporter cannot grind for a friendly jury, and
//! anyone can re-check the draw from the decision alone.
//!
//! This module holds the structures, the graph, the draw and the verification any device runs;
//! the flows of a device (report, judge, deliver, apply) are in `greffe.rs`, the sealed mail
//! in `courrier.rs`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::identite::contexte;
use crate::limites::{
    DELAI_DOSSIER_MS, JURY_ECARTES_MAX, JURY_SUPPLEANTS, JURY_TAILLE, JURY_TAILLE_REDUITE, SIGNALEMENT_PRECISION_MAX,
};
use crate::{CleAuteur, Erreur, Identite, Post, Rencontre, Resultat};

/// Domain of the case id (`blake3(domain ‖ post id)`), not a signature context.
pub const DOMAINE_DOSSIER: &str = "tilo/jury/1";

/// Why a post is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Motif {
    /// Insults, contempt, a whole group targeted.
    Haine,
    Harcelement,
    Arnaque,
    FausseInformation,
    Violence,
    Autre,
}

impl Motif {
    pub const TOUS: [Motif; 6] = [
        Motif::Haine,
        Motif::Harcelement,
        Motif::Arnaque,
        Motif::FausseInformation,
        Motif::Violence,
        Motif::Autre,
    ];

    /// French name (reference language; interfaces translate the variant).
    pub fn nom(self) -> &'static str {
        match self {
            Motif::Haine => "Haine ou mépris",
            Motif::Harcelement => "Harcèlement",
            Motif::Arnaque => "Arnaque",
            Motif::FausseInformation => "Fausse information",
            Motif::Violence => "Violence",
            Motif::Autre => "Autre",
        }
    }
}

/// The signed part of a report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuSignalement {
    pub signaleur: CleAuteur,
    /// The root post, with the author's signature.
    pub post: Post,
    pub motif: Motif,
    pub precision: String,
    pub horodatage: u64,
}

/// A report, signed by the reporter. Only the jurors' devices hold it (anti-spam); it never
/// appears in what the author or anyone else receives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Signalement {
    pub contenu: ContenuSignalement,
    pub signature: Signature,
}

impl Signalement {
    pub fn creer(identite: &Identite, post: &Post, motif: Motif, precision: &str, horodatage: u64) -> Resultat<Self> {
        let contenu = ContenuSignalement {
            signaleur: identite.cle_publique(),
            post: post.racine().clone(),
            motif,
            precision: precision.trim().chars().take(SIGNALEMENT_PRECISION_MAX).collect(),
            horodatage,
        };
        let signature = identite.signer_avec_contexte(contexte::SIGNALEMENT, &contenu)?;
        Ok(Signalement { contenu, signature })
    }

    pub fn verifier(&self) -> Resultat<()> {
        let c = &self.contenu;
        if c.post.est_relais() || c.precision.chars().count() > SIGNALEMENT_PRECISION_MAX {
            return Err(Erreur::Refus("signalement mal formé".into()));
        }
        c.post.verifier()?;
        c.signaleur
            .verifier_avec_contexte(contexte::SIGNALEMENT, c, &self.signature)
    }

    pub fn dossier(&self) -> [u8; 32] {
        id_dossier(&self.contenu.post.id())
    }
}

/// Case id: one case per post, and the seed of the draw.
pub fn id_dossier(post_id: &str) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(DOMAINE_DOSSIER.as_bytes());
    h.update(post_id.as_bytes());
    *h.finalize().as_bytes()
}

/// Rank of a key in the draw of a case: the lowest ranks are the jury.
pub fn rang(graine: &[u8; 32], cle: &CleAuteur) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(graine);
    h.update(&cle.0);
    *h.finalize().as_bytes()
}

/// A juror and the proof that it sits two (or three) meetings away from the author:
/// `chemin[0]` is author — x, the last edge ends at the juror.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Jure {
    pub cle: CleAuteur,
    pub chemin: Vec<Rencontre>,
}

impl Jure {
    /// Checks the chain of meetings from `auteur` to the juror; returns the number of hops.
    pub fn verifier_chemin(&self, auteur: &CleAuteur) -> Resultat<usize> {
        if !(2..=3).contains(&self.chemin.len()) {
            return Err(Erreur::Refus("chemin de juré invalide".into()));
        }
        let mut courant = *auteur;
        let mut vus = BTreeSet::from([courant]);
        for r in &self.chemin {
            r.verifier()?;
            let suivant = r
                .autre(&courant)
                .ok_or_else(|| Erreur::Refus("chemin de juré discontinu".into()))?;
            if !vus.insert(suivant) {
                return Err(Erreur::Refus("chemin de juré en boucle".into()));
            }
            courant = suivant;
        }
        if courant != self.cle {
            return Err(Erreur::Refus("le chemin n'aboutit pas au juré".into()));
        }
        Ok(self.chemin.len())
    }
}

/// What the author and everyone may see of a case: never the reporter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DossierPublic {
    pub post: Post,
    pub motif: Motif,
    pub ouvert_le: u64,
    /// 5, or 3 when too few independent people live around the author.
    pub taille: u8,
    /// The jurors drawn, then the alternates actually called, by increasing rank.
    pub jury: Vec<Jure>,
    /// Highest rank among the jury (the cut-off).
    pub rang_max: [u8; 32],
    /// Eligible keys ranked below the cut-off that the clerk set aside without naming them
    /// (conflict with the reporter, probation, unreachable): ≤ `JURY_ECARTES_MAX`.
    pub ecartes: u8,
}

impl DossierPublic {
    pub fn id(&self) -> [u8; 32] {
        id_dossier(&self.post.id())
    }

    pub fn auteur(&self) -> CleAuteur {
        self.post.contenu.auteur
    }

    pub fn majorite(&self) -> usize {
        self.taille as usize / 2 + 1
    }

    /// Longest jury path (2, or 3 after widening).
    pub fn sauts(&self) -> usize {
        self.jury.iter().map(|j| j.chemin.len()).max().unwrap_or(2)
    }

    /// Structure, draw and paths, as anyone can check them.
    pub fn verifier(&self) -> Resultat<()> {
        let refus = |m: &str| Err(Erreur::Refus(m.into()));
        self.post.verifier()?;
        if self.post.est_relais() {
            return refus("un dossier porte sur un post original");
        }
        let taille = self.taille as usize;
        if taille != JURY_TAILLE && taille != JURY_TAILLE_REDUITE {
            return refus("taille de jury invalide");
        }
        if self.jury.len() < taille || self.jury.len() > taille + JURY_SUPPLEANTS || self.ecartes > JURY_ECARTES_MAX {
            return refus("jury mal formé");
        }
        let auteur = self.auteur();
        let graine = self.id();
        let mut vus = BTreeSet::new();
        let mut plus_haut = [0u8; 32];
        for j in &self.jury {
            if j.cle == auteur || !vus.insert(j.cle) {
                return refus("juré en double ou auteur juré");
            }
            j.verifier_chemin(&auteur)?;
            let r = rang(&graine, &j.cle);
            if r > self.rang_max {
                return refus("juré au-delà du rang tiré");
            }
            plus_haut = plus_haut.max(r);
        }
        if plus_haut != self.rang_max {
            return refus("rang maximal inexact");
        }
        Ok(())
    }
}

/// A juror's choice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Choix {
    Maintenir,
    Retirer,
    /// Edit required, with what to change (≤ 200 characters).
    Modifier(String),
}

impl Choix {
    /// Same outcome (the text of an edit request does not split a majority).
    pub fn meme_issue(&self, autre: &Choix) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(autre)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuVerdict {
    pub dossier: [u8; 32],
    pub jure: CleAuteur,
    pub choix: Choix,
    pub horodatage: u64,
}

/// A juror's signed verdict (context `tilo/verdict/1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub contenu: ContenuVerdict,
    pub signature: Signature,
}

impl Verdict {
    pub fn creer(identite: &Identite, dossier: [u8; 32], choix: Choix, horodatage: u64) -> Resultat<Self> {
        let choix = match choix {
            Choix::Modifier(t) => Choix::Modifier(t.trim().chars().take(SIGNALEMENT_PRECISION_MAX).collect()),
            c => c,
        };
        let contenu = ContenuVerdict {
            dossier,
            jure: identite.cle_publique(),
            choix,
            horodatage,
        };
        let signature = identite.signer_avec_contexte(contexte::VERDICT, &contenu)?;
        Ok(Verdict { contenu, signature })
    }

    pub fn verifier(&self) -> Resultat<()> {
        if let Choix::Modifier(t) = &self.contenu.choix {
            if t.chars().count() > SIGNALEMENT_PRECISION_MAX {
                return Err(Erreur::Refus("demande de modification trop longue".into()));
            }
        }
        self.contenu
            .jure
            .verifier_avec_contexte(contexte::VERDICT, &self.contenu, &self.signature)
    }
}

/// A jury decision: the public case, the verdicts, the outcome. Anyone can verify it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub dossier: DossierPublic,
    pub verdicts: Vec<Verdict>,
    pub issue: Choix,
}

impl Decision {
    pub fn id(&self) -> [u8; 32] {
        self.dossier.id()
    }

    pub fn id_court(&self) -> [u8; 8] {
        id_court(&self.id())
    }

    /// The author of the judged post.
    pub fn sujet(&self) -> CleAuteur {
        self.dossier.auteur()
    }

    /// Id of the judged post.
    pub fn post_id(&self) -> String {
        self.dossier.post.id()
    }

    /// Date of the decision: the latest verdict of the majority.
    pub fn date(&self) -> u64 {
        self.verdicts
            .iter()
            .filter(|v| v.contenu.choix.meme_issue(&self.issue))
            .map(|v| v.contenu.horodatage)
            .max()
            .unwrap_or(self.dossier.ouvert_le)
    }

    /// What anyone can check from the decision alone: the post, the draw, the paths, the
    /// verdict signatures, their dates and the majority.
    pub fn verifier(&self) -> Resultat<()> {
        let refus = |m: &str| Err(Erreur::Refus(m.into()));
        self.dossier.verifier()?;
        let id = self.id();
        let jures: BTreeSet<CleAuteur> = self.dossier.jury.iter().map(|j| j.cle).collect();
        let mut votants = BTreeSet::new();
        let debut = self.dossier.ouvert_le;
        if debut < self.dossier.post.contenu.horodatage {
            return refus("dossier ouvert avant le post");
        }
        for v in &self.verdicts {
            v.verifier()?;
            let c = &v.contenu;
            if c.dossier != id || !jures.contains(&c.jure) || !votants.insert(c.jure) {
                return refus("verdict étranger au dossier");
            }
            if c.horodatage < debut || c.horodatage > debut + DELAI_DOSSIER_MS {
                return refus("verdict hors du délai du dossier");
            }
        }
        if let Choix::Modifier(t) = &self.issue {
            if t.chars().count() > SIGNALEMENT_PRECISION_MAX {
                return refus("demande de modification trop longue");
            }
        }
        let pour = self
            .verdicts
            .iter()
            .filter(|v| v.contenu.choix.meme_issue(&self.issue))
            .count();
        if pour < self.dossier.majorite() {
            return refus("pas de majorité pour cette issue");
        }
        Ok(())
    }
}

pub fn id_court(id: &[u8; 32]) -> [u8; 8] {
    id[..8].try_into().unwrap_or([0; 8])
}

/// The author shows eligible keys ranked below the cut-off that the jury left out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuContestation {
    pub dossier: [u8; 32],
    pub omis: Vec<Jure>,
    pub horodatage: u64,
}

/// Signed by the author of the judged post (context `tilo/contestation/1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contestation {
    pub auteur: CleAuteur,
    pub contenu: ContenuContestation,
    pub signature: Signature,
}

impl Contestation {
    pub fn creer(identite: &Identite, dossier: [u8; 32], omis: Vec<Jure>, horodatage: u64) -> Resultat<Self> {
        let contenu = ContenuContestation {
            dossier,
            omis,
            horodatage,
        };
        Ok(Contestation {
            auteur: identite.cle_publique(),
            signature: identite.signer_avec_contexte(contexte::CONTESTATION, &contenu)?,
            contenu,
        })
    }

    /// Valid against this decision if signed by its subject and if more keys than the clerk
    /// set aside are eligible, ranked below the cut-off and missing from the jury.
    /// `exclus`: keys the verifier knows to be excluded (author's met contacts and circle).
    pub fn verifier(&self, decision: &Decision, exclus: &BTreeSet<CleAuteur>) -> Resultat<()> {
        let d = &decision.dossier;
        if self.auteur != d.auteur() || self.contenu.dossier != d.id() {
            return Err(Erreur::Refus("contestation étrangère à la décision".into()));
        }
        self.auteur
            .verifier_avec_contexte(contexte::CONTESTATION, &self.contenu, &self.signature)?;
        let jures: BTreeSet<CleAuteur> = d.jury.iter().map(|j| j.cle).collect();
        let graine = d.id();
        let mut omis = BTreeSet::new();
        for j in &self.contenu.omis {
            let sauts = j.verifier_chemin(&d.auteur())?;
            if sauts <= d.sauts()
                && !jures.contains(&j.cle)
                && !exclus.contains(&j.cle)
                && rang(&graine, &j.cle) < d.rang_max
            {
                omis.insert(j.cle);
            }
        }
        if omis.len() <= d.ecartes as usize {
            return Err(Erreur::Refus("aucun juré éligible omis".into()));
        }
        Ok(())
    }
}

// --- The graph of meetings, as known to one device ---

/// Signed meetings and sponsorships a device holds (its contacts, and the bundles it keeps).
#[derive(Clone, Debug, Default)]
pub struct Graphe {
    aretes: BTreeMap<CleAuteur, BTreeMap<CleAuteur, Rencontre>>,
    parrains: BTreeMap<CleAuteur, BTreeSet<CleAuteur>>,
    filleuls: BTreeMap<CleAuteur, BTreeSet<CleAuteur>>,
}

impl Graphe {
    /// Adds an already verified meeting.
    pub fn ajouter_rencontre(&mut self, r: &Rencontre) {
        let (a, b) = (r.contenu.a, r.contenu.b);
        self.aretes.entry(a).or_default().entry(b).or_insert_with(|| r.clone());
        self.aretes.entry(b).or_default().entry(a).or_insert_with(|| r.clone());
    }

    /// Adds an already verified sponsorship.
    pub fn ajouter_parrainage(&mut self, parrain: CleAuteur, filleul: CleAuteur) {
        self.parrains.entry(filleul).or_default().insert(parrain);
        self.filleuls.entry(parrain).or_default().insert(filleul);
    }

    pub fn voisins(&self, cle: &CleAuteur) -> Vec<CleAuteur> {
        self.aretes.get(cle).map(|m| m.keys().copied().collect()).unwrap_or_default()
    }

    pub fn rencontre(&self, a: &CleAuteur, b: &CleAuteur) -> Option<&Rencontre> {
        self.aretes.get(a)?.get(b)
    }

    pub fn parrains_de(&self, cle: &CleAuteur) -> BTreeSet<CleAuteur> {
        self.parrains.get(cle).cloned().unwrap_or_default()
    }

    pub fn filleuls_de(&self, cle: &CleAuteur) -> BTreeSet<CleAuteur> {
        self.filleuls.get(cle).cloned().unwrap_or_default()
    }

    /// The sponsorship circle: sponsors, sponsees, and their own sponsors and sponsees.
    pub fn cercle_parrainage(&self, cle: &CleAuteur) -> BTreeSet<CleAuteur> {
        let premiers: BTreeSet<CleAuteur> = self.parrains_de(cle).union(&self.filleuls_de(cle)).copied().collect();
        let mut cercle = premiers.clone();
        for p in &premiers {
            cercle.extend(self.parrains_de(p));
            cercle.extend(self.filleuls_de(p));
        }
        cercle.remove(cle);
        cercle
    }

    /// Keys excluded from judging `auteur`, as anyone holding the same evidence sees them:
    /// the author, its met contacts and its sponsorship circle.
    pub fn exclus(&self, auteur: &CleAuteur) -> BTreeSet<CleAuteur> {
        let mut e: BTreeSet<CleAuteur> = self.voisins(auteur).into_iter().collect();
        e.extend(self.cercle_parrainage(auteur));
        e.insert(*auteur);
        e
    }

    /// Keys at exactly 2 hops (and at exactly 3) from `auteur`, each with one proof path,
    /// chosen deterministically (smallest intermediate keys).
    pub fn a_distance(&self, auteur: &CleAuteur) -> (Vec<Jure>, Vec<Jure>) {
        let mut chemins: BTreeMap<CleAuteur, Vec<Rencontre>> = BTreeMap::new();
        let mut distance: BTreeMap<CleAuteur, usize> = BTreeMap::from([(*auteur, 0)]);
        let mut file = VecDeque::from([*auteur]);
        while let Some(k) = file.pop_front() {
            let d = distance[&k];
            if d == 3 {
                continue;
            }
            for v in self.voisins(&k) {
                if distance.contains_key(&v) {
                    continue;
                }
                distance.insert(v, d + 1);
                let mut c = chemins.get(&k).cloned().unwrap_or_default();
                if let Some(r) = self.rencontre(&k, &v) {
                    c.push(r.clone());
                }
                chemins.insert(v, c);
                file.push_back(v);
            }
        }
        let mut deux = vec![];
        let mut trois = vec![];
        for (cle, chemin) in chemins {
            match distance[&cle] {
                2 => deux.push(Jure { cle, chemin }),
                3 => trois.push(Jure { cle, chemin }),
                _ => {}
            }
        }
        (deux, trois)
    }

    /// Shortest route `de` → `vers` along meetings, never through `eviter`; the route lists
    /// the hops after `de`, destination last.
    pub fn route(&self, de: &CleAuteur, vers: &CleAuteur, eviter: &CleAuteur) -> Option<Vec<CleAuteur>> {
        let mut precedent: BTreeMap<CleAuteur, CleAuteur> = BTreeMap::new();
        let mut file = VecDeque::from([(*de, 0usize)]);
        let mut vus = BTreeSet::from([*de, *eviter]);
        while let Some((k, d)) = file.pop_front() {
            if k == *vers {
                let mut route = vec![k];
                let mut c = k;
                while let Some(p) = precedent.get(&c) {
                    if p == de {
                        break;
                    }
                    route.push(*p);
                    c = *p;
                }
                route.reverse();
                return Some(route);
            }
            if d >= crate::limites::ROUTE_MAX {
                continue;
            }
            for v in self.voisins(&k) {
                if vus.insert(v) {
                    precedent.insert(v, k);
                    file.push_back((v, d + 1));
                }
            }
        }
        None
    }
}

/// Result of a draw: candidates by increasing rank (the jury first, then the alternates).
#[derive(Clone, Debug, PartialEq)]
pub struct Tirage {
    pub taille: usize,
    pub candidats: Vec<Jure>,
    /// Ranks of the keys set aside by the clerk (not named in the case).
    pub ecartes: Vec<[u8; 32]>,
}

impl Tirage {
    pub fn rang_max(&self, graine: &[u8; 32], appeles: usize) -> [u8; 32] {
        self.candidats
            .iter()
            .take(appeles)
            .map(|j| rang(graine, &j.cle))
            .max()
            .unwrap_or([0; 32])
    }

    /// Set-aside keys ranked below the cut-off.
    pub fn ecartes_sous(&self, rang_max: &[u8; 32]) -> u8 {
        self.ecartes.iter().filter(|r| *r < rang_max).count().min(u8::MAX as usize) as u8
    }
}

/// Draws the jury of a case. `graphe_exclus`: keys excluded for everyone (author, its met
/// contacts, its circle); `ecarter`: keys the clerk sets aside (the reporter's circle,
/// probation, unreachable). 5 at 2 hops; otherwise widen to 3 hops; otherwise 3 jurors;
/// fewer than 3: no jury.
pub fn tirer(
    graine: &[u8; 32],
    deux: &[Jure],
    trois: &[Jure],
    graphe_exclus: &BTreeSet<CleAuteur>,
    ecarter: &dyn Fn(&Jure) -> bool,
) -> Option<Tirage> {
    let classer = |pool: Vec<&Jure>| {
        let mut eligibles: Vec<(&Jure, [u8; 32])> = pool
            .into_iter()
            .filter(|j| !graphe_exclus.contains(&j.cle))
            .map(|j| (j, rang(graine, &j.cle)))
            .collect();
        eligibles.sort_by_key(|x| x.1);
        let mut candidats = vec![];
        let mut ecartes = vec![];
        for (j, r) in eligibles {
            if ecarter(j) {
                ecartes.push(r);
            } else {
                candidats.push(j.clone());
            }
        }
        (candidats, ecartes)
    };
    let (mut candidats, mut ecartes) = classer(deux.iter().collect());
    if candidats.len() < JURY_TAILLE {
        (candidats, ecartes) = classer(deux.iter().chain(trois.iter()).collect());
    }
    let taille = if candidats.len() >= JURY_TAILLE {
        JURY_TAILLE
    } else if candidats.len() >= JURY_TAILLE_REDUITE {
        JURY_TAILLE_REDUITE
    } else {
        return None;
    };
    candidats.truncate(taille + JURY_SUPPLEANTS);
    Some(Tirage {
        taille,
        candidats,
        ecartes,
    })
}

/// Eligible keys ranked below the cut-off that the jury left out, as the verifier sees them.
pub fn omis(decision: &Decision, graphe: &Graphe) -> Vec<Jure> {
    let d = &decision.dossier;
    let auteur = d.auteur();
    let exclus = graphe.exclus(&auteur);
    let jures: BTreeSet<CleAuteur> = d.jury.iter().map(|j| j.cle).collect();
    let graine = d.id();
    let (deux, trois) = graphe.a_distance(&auteur);
    let pool: Vec<Jure> = if d.sauts() >= 3 {
        deux.into_iter().chain(trois).collect()
    } else {
        deux
    };
    pool.into_iter()
        .filter(|j| !exclus.contains(&j.cle) && !jures.contains(&j.cle) && rang(&graine, &j.cle) < d.rang_max)
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::identite::tests::rencontre_entre;
    use crate::{Audience, Brouillon, Genre};

    pub(crate) fn ids(n: usize) -> Vec<Identite> {
        (0..n)
            .map(|i| Identite::generer(&format!("P{i}"), 46.5, 6.6).unwrap())
            .collect()
    }

    pub(crate) fn post_de(id: &Identite, texte: &str) -> Post {
        Post::creer(
            id,
            1,
            Brouillon {
                texte,
                media: None,
                relayable: true,
                audience: Audience::tous(),
                remplace: None,
                langue: None,
                genre: Genre::Post,
            },
        )
        .unwrap()
    }

    /// Author 0; x = 1..=3 its met contacts; each x met 4 further people (2 hops).
    fn monde() -> (Vec<Identite>, Graphe) {
        let gens = ids(16);
        let mut g = Graphe::default();
        for x in 1..=3 {
            g.ajouter_rencontre(&rencontre_entre(&gens[0], &gens[x]));
            for k in 0..4 {
                let j = 4 + (x - 1) * 4 + k;
                g.ajouter_rencontre(&rencontre_entre(&gens[x], &gens[j]));
            }
        }
        (gens, g)
    }

    #[test]
    fn tirage_deterministe_et_independant_du_signaleur() {
        let (gens, g) = monde();
        let post = post_de(&gens[0], "Un post");
        let graine = id_dossier(&post.id());
        let (deux, trois) = g.a_distance(&gens[0].cle_publique());
        assert_eq!(deux.len(), 12);
        assert!(trois.is_empty());
        let exclus = g.exclus(&gens[0].cle_publique());
        let a = tirer(&graine, &deux, &trois, &exclus, &|_| false).unwrap();
        let b = tirer(&graine, &deux, &trois, &exclus, &|_| false).unwrap();
        assert_eq!(a, b, "the seed is the post: same draw for every reporter");
        assert_eq!(a.taille, 5);
        assert_eq!(a.candidats.len(), 9);
        for j in &a.candidats {
            assert_eq!(j.verifier_chemin(&gens[0].cle_publique()).unwrap(), 2);
        }
    }

    #[test]
    fn cercle_de_parrainage_jamais_tire() {
        let (gens, mut g) = monde();
        let auteur = gens[0].cle_publique();
        // 4 sponsors the author; 5 sponsors 4 (the sponsor's own sponsor); 6 is sponsored by
        // the author's sponsee 7.
        g.ajouter_parrainage(gens[4].cle_publique(), auteur);
        g.ajouter_parrainage(gens[5].cle_publique(), gens[4].cle_publique());
        g.ajouter_parrainage(auteur, gens[7].cle_publique());
        g.ajouter_parrainage(gens[7].cle_publique(), gens[6].cle_publique());
        let exclus = g.exclus(&auteur);
        for i in [1, 2, 3, 4, 5, 6, 7] {
            assert!(exclus.contains(&gens[i].cle_publique()), "{i} excluded");
        }
        let post = post_de(&gens[0], "Un post");
        let (deux, trois) = g.a_distance(&auteur);
        let t = tirer(&id_dossier(&post.id()), &deux, &trois, &exclus, &|_| false).unwrap();
        assert!(t.candidats.iter().all(|j| !exclus.contains(&j.cle)));
    }

    #[test]
    fn elargir_a_trois_sauts_puis_jury_de_trois_puis_rien() {
        let gens = ids(10);
        let a = gens[0].cle_publique();
        let mut g = Graphe::default();
        // a — 1 — {2, 3}; 2 — {4, 5}: two at 2 hops, two at 3 hops.
        g.ajouter_rencontre(&rencontre_entre(&gens[0], &gens[1]));
        g.ajouter_rencontre(&rencontre_entre(&gens[1], &gens[2]));
        g.ajouter_rencontre(&rencontre_entre(&gens[1], &gens[3]));
        g.ajouter_rencontre(&rencontre_entre(&gens[2], &gens[4]));
        g.ajouter_rencontre(&rencontre_entre(&gens[2], &gens[5]));
        let graine = [7u8; 32];
        let (deux, trois) = g.a_distance(&a);
        assert_eq!((deux.len(), trois.len()), (2, 2));
        let t = tirer(&graine, &deux, &trois, &g.exclus(&a), &|_| false).unwrap();
        assert_eq!(t.taille, 3, "widened to 3 hops, still fewer than 5: jury of 3");
        assert_eq!(t.candidats.len(), 4);
        // Set two aside: fewer than 3 left, no jury.
        let deux_cles: BTreeSet<CleAuteur> = deux.iter().map(|j| j.cle).collect();
        assert!(tirer(&graine, &deux, &trois, &g.exclus(&a), &|j| deux_cles.contains(&j.cle)).is_none());
    }

    pub(crate) fn decision_de(gens: &[Identite], g: &Graphe, post: &Post, choix: Choix) -> Decision {
        let auteur = post.contenu.auteur;
        let graine = id_dossier(&post.id());
        let (deux, trois) = g.a_distance(&auteur);
        let t = tirer(&graine, &deux, &trois, &g.exclus(&auteur), &|_| false).unwrap();
        let jury: Vec<Jure> = t.candidats[..t.taille].to_vec();
        let dossier = DossierPublic {
            post: post.clone(),
            motif: Motif::Haine,
            ouvert_le: post.contenu.horodatage,
            taille: t.taille as u8,
            rang_max: t.rang_max(&graine, t.taille),
            ecartes: 0,
            jury: jury.clone(),
        };
        let verdicts = jury
            .iter()
            .take(dossier.majorite())
            .map(|j| {
                let id = gens.iter().find(|i| i.cle_publique() == j.cle).unwrap();
                Verdict::creer(id, graine, choix.clone(), post.contenu.horodatage + 1).unwrap()
            })
            .collect();
        Decision {
            dossier,
            verdicts,
            issue: choix,
        }
    }

    #[test]
    fn decision_verifiable_et_falsifications_refusees() {
        let (gens, g) = monde();
        let post = post_de(&gens[0], "Un post");
        let d = decision_de(&gens, &g, &post, Choix::Retirer);
        d.verifier().unwrap();
        assert!(omis(&d, &g).is_empty());

        // A verdict signed under another context.
        let mut e = d.clone();
        let v = &mut e.verdicts[0];
        let id = gens.iter().find(|i| i.cle_publique() == v.contenu.jure).unwrap();
        v.signature = id.signer_avec_contexte(contexte::POST, &v.contenu).unwrap();
        assert!(e.verifier().is_err());

        // A verdict from a key outside the jury.
        let mut e = d.clone();
        let dehors = Identite::generer("Dehors", 46.5, 6.6).unwrap();
        e.verdicts[0] = Verdict::creer(&dehors, d.id(), Choix::Retirer, post.contenu.horodatage + 1).unwrap();
        assert!(e.verifier().is_err());

        // A juror beyond the cut-off.
        let mut e = d.clone();
        let (deux, _) = g.a_distance(&gens[0].cle_publique());
        let dehors = deux
            .into_iter()
            .find(|j| rang(&d.id(), &j.cle) > d.dossier.rang_max)
            .unwrap();
        e.dossier.jury[0] = dehors;
        assert!(e.verifier().is_err());

        // No majority for the outcome claimed.
        let mut e = d.clone();
        e.issue = Choix::Maintenir;
        assert!(e.verifier().is_err());

        // Verdict outside the case window.
        let mut e = d.clone();
        let v = &e.verdicts[0];
        let id = gens.iter().find(|i| i.cle_publique() == v.contenu.jure).unwrap();
        e.verdicts[0] = Verdict::creer(id, d.id(), Choix::Retirer, d.dossier.ouvert_le + DELAI_DOSSIER_MS + 1).unwrap();
        assert!(e.verifier().is_err());
    }

    #[test]
    fn omission_contestee_par_l_auteur() {
        let (gens, g) = monde();
        let post = post_de(&gens[0], "Un post");
        let mut d = decision_de(&gens, &g, &post, Choix::Retirer);
        // The clerk drops the lowest-ranked juror and calls an alternate instead.
        let graine = d.id();
        let (deux, trois) = g.a_distance(&gens[0].cle_publique());
        let t = tirer(&graine, &deux, &trois, &g.exclus(&gens[0].cle_publique()), &|_| false).unwrap();
        let ecarte = d.dossier.jury.remove(0);
        d.dossier.jury.push(t.candidats[5].clone());
        d.dossier.rang_max = rang(&graine, &t.candidats[5].cle);
        d.verdicts.retain(|v| v.contenu.jure != ecarte.cle);
        let alt = gens.iter().find(|i| i.cle_publique() == t.candidats[5].cle).unwrap();
        d.verdicts
            .push(Verdict::creer(alt, graine, Choix::Retirer, post.contenu.horodatage + 1).unwrap());
        d.verifier().unwrap();
        assert_eq!(omis(&d, &g).len(), 1, "a verifier holding the graph sees the omission");
        let c = Contestation::creer(&gens[0], graine, omis(&d, &g), post.contenu.horodatage + 2).unwrap();
        c.verifier(&d, &g.exclus(&gens[0].cle_publique())).unwrap();
        // Only the author may contest.
        let faux = Contestation::creer(&gens[1], graine, omis(&d, &g), post.contenu.horodatage + 2).unwrap();
        assert!(faux.verifier(&d, &BTreeSet::new()).is_err());
        // With one key declared set aside, the same omission is tolerated.
        d.dossier.ecartes = 1;
        assert!(c.verifier(&d, &BTreeSet::new()).is_err());
    }

    #[test]
    fn le_signaleur_n_apparait_pas_dans_la_decision() {
        let (gens, g) = monde();
        let post = post_de(&gens[0], "Un post");
        let signaleur = Identite::generer("Signaleur", 46.5, 6.6).unwrap();
        let s = Signalement::creer(&signaleur, &post, Motif::Haine, "insultant", post.contenu.horodatage).unwrap();
        s.verifier().unwrap();
        let d = decision_de(&gens, &g, &post, Choix::Retirer);
        let octets = postcard::to_stdvec(&d).unwrap();
        let cle = signaleur.cle_publique().0;
        assert!(!octets.windows(32).any(|w| w == cle), "the reporter's key is not in the decision");
        let octets = postcard::to_stdvec(&d.dossier).unwrap();
        assert!(!octets.windows(32).any(|w| w == cle));
    }

    #[test]
    fn route_qui_evite_l_auteur() {
        let gens = ids(5);
        let mut g = Graphe::default();
        // clerk 0 — author 1 — juror 2, and 0 — 3 — 4 — 2.
        g.ajouter_rencontre(&rencontre_entre(&gens[0], &gens[1]));
        g.ajouter_rencontre(&rencontre_entre(&gens[1], &gens[2]));
        g.ajouter_rencontre(&rencontre_entre(&gens[0], &gens[3]));
        g.ajouter_rencontre(&rencontre_entre(&gens[3], &gens[4]));
        g.ajouter_rencontre(&rencontre_entre(&gens[4], &gens[2]));
        let c = |i: usize| gens[i].cle_publique();
        assert_eq!(g.route(&c(0), &c(2), &c(1)).unwrap(), vec![c(3), c(4), c(2)]);
        assert_eq!(g.route(&c(0), &c(2), &c(3)).unwrap(), vec![c(1), c(2)]);
        let mut h = Graphe::default();
        h.ajouter_rencontre(&rencontre_entre(&gens[0], &gens[1]));
        h.ajouter_rencontre(&rencontre_entre(&gens[1], &gens[2]));
        assert!(h.route(&c(0), &c(2), &c(1)).is_none(), "only through the author: refused");
    }
}
