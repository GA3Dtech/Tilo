//! Public channels: the door to the outside, voluntary on both sides.
//!
//! - a **topic** (`sujet`) (#rust, #garden): the author publishes on it, the reader follows it;
//! - the **neighbourhood** (`quartier`) ("Around me"): a post published only "around me"
//!   (`à la ronde`) also circulates there, to the neighbours registered within its radius.
//!
//! - a **Tilo point** (`Canal::Point`): a shop window, a place, a listing; see `points_compte.rs`.
//!
//! Only sponsored authors are accepted there (and, in a point's channel, the point's author). In the real app, each channel is
//! a peer-to-peer room (Iroh topic broadcast; for the neighbourhood, one room per
//! geographic cell and its neighbours). Here, the transport is left to the caller.

use crate::compte::{cle_auteur_sujet, Bilan};
use crate::depot::{Liste, Statut};
use crate::limites::RAYONS_KM;
use crate::points::IdPoint;
use crate::{geohash, maintenant_ms, CleAuteur, Compte, Erreur, Post, PublicationSujet, Resultat};

const REGLAGE_SUJETS: &str = "sujets_suivis";
const REGLAGE_INTERETS: &str = "groupes_interets";
const REGLAGE_QUARTIER: &str = "quartier_rayon";

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Canal {
    Sujet(String),
    Quartier,
    /// The channel of a Tilo point (shop window, place, listing…).
    Point(IdPoint),
}

impl Canal {
    pub fn nom(&self) -> String {
        match self {
            Canal::Sujet(s) => format!("#{s}"),
            Canal::Quartier => "Autour de moi".into(),
            Canal::Point(id) => format!("◎ {}", &id.hex()[..8]),
        }
    }
}

/// A showcase in the central street: a contact's, or that of a neighbour registered in the neighbourhood.
#[derive(Clone, Debug)]
pub struct Vitrine {
    pub auteur: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub contact: bool,
    pub posts: Vec<Post>,
}

impl Compte {
    // --- Followed topics ---

    pub fn sujets_suivis(&self) -> Resultat<Vec<String>> {
        Ok(self
            .depot
            .reglage(REGLAGE_SUJETS)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    /// Follows (or unfollows) a topic. Unfollowing erases the posts from strangers received through it.
    pub fn suivre(&mut self, sujet: &str, oui: bool) -> Resultat<()> {
        let sujet = crate::normaliser_sujet(sujet);
        if sujet.is_empty() {
            return Err(Erreur::Refus("sujet vide".into()));
        }
        let mut suivis = self.sujets_suivis()?;
        suivis.retain(|s| *s != sujet);
        if oui {
            suivis.push(sujet);
        }
        self.depot
            .definir_reglage(REGLAGE_SUJETS, Some(&postcard::to_stdvec(&suivis)?))?;
        self.nettoyer_inconnus()?;
        Ok(())
    }

    /// Radius of the neighbourhood I follow ("Around me"), or `None`.
    pub fn quartier(&self) -> Resultat<Option<u16>> {
        Ok(self
            .depot
            .reglage(REGLAGE_QUARTIER)?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// Registers to the neighbourhood within a radius (or unregisters with `None`).
    pub fn suivre_quartier(&mut self, rayon_km: Option<u16>) -> Resultat<()> {
        if rayon_km.is_some_and(|r| r == 0 || r > *RAYONS_KM.last().unwrap_or(&20)) {
            return Err(Erreur::Refus("rayon hors limites".into()));
        }
        match rayon_km {
            Some(r) => self
                .depot
                .definir_reglage(REGLAGE_QUARTIER, Some(&postcard::to_stdvec(&r)?))?,
            None => self.depot.definir_reglage(REGLAGE_QUARTIER, None)?,
        }
        self.nettoyer_inconnus()?;
        Ok(())
    }

    pub fn suit(&self, canal: &Canal) -> Resultat<bool> {
        Ok(match canal {
            Canal::Sujet(s) => self.sujets_suivis()?.contains(s),
            Canal::Quartier => self.quartier()?.is_some(),
            Canal::Point(id) => self.points_suivis()?.contains(id),
        })
    }

    /// Is this post from a stranger permitted to me by a channel I follow?
    fn admis_par_canal(&self, post: &Post) -> Resultat<bool> {
        let audience = &post.contenu.audience;
        let suivis = self.sujets_suivis()?;
        if audience.sujets.iter().any(|s| suivis.contains(s)) {
            return Ok(true);
        }
        if !audience.points.is_empty() {
            let points = self.points_suivis()?;
            if audience.points.iter().any(|p| points.contains(p)) {
                return Ok(true);
            }
        }
        if let (true, Some(mon_rayon), Some(son_rayon)) =
            (audience.publie_au_quartier(), self.quartier()?, audience.rayon_km)
        {
            let distance = geohash::distance_km(&post.contenu.zone, &self.identite.zone);
            return Ok(distance.is_some_and(|d| d <= mon_rayon.min(son_rayon) as f64));
        }
        Ok(false)
    }

    /// Erases the posts from strangers that no followed channel justifies any more.
    pub(crate) fn nettoyer_inconnus(&mut self) -> Resultat<usize> {
        let mut retires = 0;
        for post in self.depot.posts(usize::MAX)? {
            let auteur = post.contenu.auteur;
            if auteur != self.cle() && !self.est_contact(&auteur)? && !self.admis_par_canal(&post)? {
                self.depot.supprimer_post(&post.id())?;
                retires += 1;
            }
        }
        Ok(retires)
    }

    // --- Interest groups (feed filters) ---

    /// My interest groups: a name and hashtags, to filter my feed.
    pub fn groupes_interets(&self) -> Resultat<Vec<(String, Vec<String>)>> {
        Ok(self
            .depot
            .reglage(REGLAGE_INTERETS)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    pub fn definir_groupe_interets(&mut self, nom: &str, tags: &[String]) -> Resultat<()> {
        let mut groupes = self.groupes_interets()?;
        groupes.retain(|(n, _)| n != nom);
        if !tags.is_empty() {
            groupes.push((
                nom.to_string(),
                tags.iter()
                    .map(|t| crate::normaliser_sujet(t))
                    .filter(|t| !t.is_empty())
                    .collect(),
            ));
        }
        self.depot
            .definir_reglage(REGLAGE_INTERETS, Some(&postcard::to_stdvec(&groupes)?))
    }

    // --- What I broadcast ---

    /// My posts currently published on this channel (what I broadcast in its room).
    pub fn publications(&self, canal: &Canal) -> Resultat<Vec<PublicationSujet>> {
        if self.en_pause()? {
            return Ok(vec![]);
        }
        let maintenant = maintenant_ms();
        let parrainages = self.parrainages_recus()?;
        let mut attestations = Some(self.mes_attestations()?);
        let mut liste = Vec::new();
        for post in self.mes_posts()? {
            let statut = self.depot.statut(&post.id())?;
            let vitrine = statut == Some(Statut::Vitrine);
            let vivant = vitrine || (statut == Some(Statut::Actif) && !post.expire(maintenant));
            let audience = &post.contenu.audience;
            let dedans = match canal {
                Canal::Sujet(s) => audience.sujets.contains(s),
                Canal::Quartier => audience.publie_au_quartier() && !post.est_relais(),
                Canal::Point(id) => audience.points.contains(id) && !post.est_relais(),
            };
            if vivant && dedans {
                liste.push(PublicationSujet {
                    post,
                    parrainages: parrainages.clone(),
                    vitrine,
                    attestations: attestations.take(),
                });
            }
        }
        Ok(liste)
    }

    pub fn publications_sujet(&self, sujet: &str) -> Resultat<Vec<PublicationSujet>> {
        self.publications(&Canal::Sujet(sujet.to_string()))
    }

    /// The topics I am currently publishing on (for the topic directory).
    pub fn sujets_publies(&self) -> Resultat<Vec<String>> {
        let mut sujets: Vec<String> = Vec::new();
        for post in self.mes_posts()? {
            for s in &post.contenu.audience.sujets {
                if !sujets.contains(s) && !self.publications_sujet(s)?.is_empty() {
                    sujets.push(s.clone());
                }
            }
        }
        Ok(sujets)
    }

    // --- What I receive ---

    pub fn integrer_sujet(
        &mut self,
        sujet: &str,
        auteur: CleAuteur,
        publications: Vec<PublicationSujet>,
    ) -> Resultat<Bilan> {
        self.integrer_canal(&Canal::Sujet(sujet.to_string()), auteur, publications)
    }

    /// Integrates what an author is currently publishing on a channel I follow.
    /// Only sponsored authors are accepted; what they no longer publish disappears.
    pub fn integrer_canal(
        &mut self,
        canal: &Canal,
        auteur: CleAuteur,
        publications: Vec<PublicationSujet>,
    ) -> Resultat<Bilan> {
        let mut bilan = Bilan::default();
        if auteur == self.cle()
            || self.est_contact(&auteur)?
            || !self.suit(canal)?
            || self.depot.liste(Liste::Masques)?.contains(&auteur)
        {
            return Ok(bilan); // my contacts go through their manifest
        }
        let dans_canal = |p: &Post| match canal {
            Canal::Sujet(s) => p.contenu.audience.sujets.contains(s),
            Canal::Quartier => p.contenu.audience.publie_au_quartier(),
            Canal::Point(id) => p.contenu.audience.points.contains(id),
        };
        // Oldest first, so per-day caps (shop windows) always keep the same posts.
        let mut publications = publications;
        publications.sort_by_key(|p| p.post.contenu.horodatage);
        let mut memo = self.memo_inconnu(&auteur)?.unwrap_or_default();
        if let Some(a) = publications
            .iter()
            .find_map(|p| p.attestations.clone())
            .filter(|a| a.auteur == auteur)
        {
            self.recevoir_attestations(a)?;
        }
        let mut ids = Vec::new();
        for publication in publications {
            let post = publication.post;
            let parraine = publication
                .parrainages
                .iter()
                .any(|p| p.contenu.filleul == auteur && p.verifier().is_ok());
            let admis = match canal {
                Canal::Point(id) => self.admis_dans_point(id, &post, parraine)?,
                _ => parraine,
            };
            if post.contenu.auteur != auteur
                || !admis
                || !dans_canal(&post)
                || post.verifier().is_err()
                || !self.admis_par_canal(&post)?
            {
                bilan.rejetes += 1;
                continue;
            }
            match self.controler_post(&post)? {
                crate::compte::Controle::Accepte => {}
                crate::compte::Controle::Refuse => {
                    bilan.rejetes += 1;
                    continue;
                }
                crate::compte::Controle::RefusePalier => {
                    bilan.rejetes += 1;
                    bilan.rejetes_palier += 1;
                    continue;
                }
            }
            for p in &publication.parrainages {
                if !memo.parrains.contains(&p.contenu.nom_parrain) {
                    memo.parrains.push(p.contenu.nom_parrain.clone());
                }
            }
            let id = post.id();
            memo.vitrine.retain(|v| *v != id);
            if publication.vitrine {
                memo.vitrine.push(id.clone());
            }
            ids.push(id);
            if self.depot.inserer_post(&post)? {
                bilan.nouveaux += 1;
            }
        }
        for post in self.depot.posts(usize::MAX)? {
            if post.contenu.auteur == auteur && dans_canal(&post) && !ids.contains(&post.id()) {
                self.depot.supprimer_post(&post.id())?;
                memo.vitrine.retain(|v| *v != post.id());
                bilan.retires += 1;
            }
        }
        if !ids.is_empty() {
            match canal {
                Canal::Sujet(s) => memo.sujet = s.clone(),
                Canal::Quartier => memo.quartier = true,
                Canal::Point(_) => {}
            }
        }
        if !memo.parrains.is_empty() {
            self.depot
                .definir_reglage(&cle_auteur_sujet(&auteur), Some(&postcard::to_stdvec(&memo)?))?;
        }
        Ok(bilan)
    }

    // --- Showcases ---

    /// A person's current posts (contact or neighbour), newest to oldest.
    pub fn posts_de(&self, cle: &CleAuteur) -> Resultat<Vec<Post>> {
        Ok(self
            .depot
            .posts(usize::MAX)?
            .into_iter()
            .filter(|p| p.contenu.auteur == *cle)
            .collect())
    }

    /// A person's showcase: what they chose to keep in the spotlight.
    pub fn vitrine_de(&self, cle: &CleAuteur) -> Resultat<Vec<Post>> {
        let mut liste = Vec::new();
        for post in self.posts_de(cle)? {
            if self.en_vitrine(&post)? {
                liste.push(post);
            }
        }
        Ok(liste)
    }

    /// The central street: all the showcases I know of, contacts and neighbourhood neighbours.
    pub fn rue_centrale(&self) -> Resultat<Vec<Vitrine>> {
        let masques = self.depot.liste(Liste::Masques)?;
        let mut auteurs: Vec<(CleAuteur, String, String, bool)> = self
            .contacts()?
            .into_iter()
            .filter(|c| !c.en_pause)
            .map(|c| (c.cle, c.nom, c.zone, true))
            .collect();
        for post in self.depot.posts(usize::MAX)? {
            let a = post.contenu.auteur;
            if a != self.cle() && !auteurs.iter().any(|(c, ..)| *c == a) {
                auteurs.push((a, post.contenu.nom_auteur.clone(), post.contenu.zone.clone(), false));
            }
        }
        let mut rue = Vec::new();
        for (auteur, nom, zone, contact) in auteurs {
            if masques.contains(&auteur) {
                continue;
            }
            let posts = self.vitrine_de(&auteur)?;
            if !posts.is_empty() {
                rue.push(Vitrine {
                    auteur,
                    nom,
                    zone,
                    contact,
                    posts,
                });
            }
        }
        Ok(rue)
    }
}
