//! Canaux publics : la porte vers l'extérieur, volontaire des deux côtés.
//!
//! - un **sujet** (#rust, #jardin) : l'auteur publie dessus, le lecteur le suit ;
//! - le **quartier** (« Autour de moi ») : un post publié seulement « à la ronde »
//!   y circule aussi, vers les voisins inscrits dans son rayon.
//!
//! Seuls les auteurs parrainés y sont acceptés. Dans la vraie appli, chaque canal est
//! un salon pair à pair (diffusion par sujet d'Iroh ; pour le quartier, un salon par
//! case géographique et ses voisines). Ici, le transport est laissé à l'appelant.

use crate::compte::{cle_auteur_sujet, Bilan};
use crate::depot::{Liste, Statut};
use crate::limites::{DUREE_VIE_MS, RAYONS_KM};
use crate::{geohash, maintenant_ms, CleAuteur, Compte, Erreur, Post, PublicationSujet, Resultat};

const REGLAGE_SUJETS: &str = "sujets_suivis";
const REGLAGE_INTERETS: &str = "groupes_interets";
const REGLAGE_QUARTIER: &str = "quartier_rayon";

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Canal {
    Sujet(String),
    Quartier,
}

impl Canal {
    pub fn nom(&self) -> String {
        match self {
            Canal::Sujet(s) => format!("#{s}"),
            Canal::Quartier => "Autour de moi".into(),
        }
    }
}

/// Une vitrine de la rue centrale : celle d'un contact, ou d'un voisin inscrit au quartier.
#[derive(Clone, Debug)]
pub struct Vitrine {
    pub auteur: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub contact: bool,
    pub posts: Vec<Post>,
}

impl Compte {
    // --- Sujets suivis ---

    pub fn sujets_suivis(&self) -> Resultat<Vec<String>> {
        Ok(self
            .depot
            .reglage(REGLAGE_SUJETS)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    /// Suivre (ou ne plus suivre) un sujet. Ne plus suivre efface les posts d'inconnus reçus par lui.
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

    /// Rayon du quartier que je suis (« Autour de moi »), ou `None`.
    pub fn quartier(&self) -> Resultat<Option<u16>> {
        Ok(self
            .depot
            .reglage(REGLAGE_QUARTIER)?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// S'inscrire au quartier dans un rayon (ou s'en désinscrire avec `None`).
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
        })
    }

    /// Ce post d'un inconnu m'est-il permis par un canal que je suis ?
    fn admis_par_canal(&self, post: &Post) -> Resultat<bool> {
        let audience = &post.contenu.audience;
        let suivis = self.sujets_suivis()?;
        if audience.sujets.iter().any(|s| suivis.contains(s)) {
            return Ok(true);
        }
        if let (true, Some(mon_rayon), Some(son_rayon)) =
            (audience.publie_au_quartier(), self.quartier()?, audience.rayon_km)
        {
            let distance = geohash::distance_km(&post.contenu.zone, &self.identite.zone);
            return Ok(distance.is_some_and(|d| d <= mon_rayon.min(son_rayon) as f64));
        }
        Ok(false)
    }

    /// Efface les posts d'inconnus qu'aucun canal suivi ne justifie plus.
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

    // --- Groupes d'intérêts (filtres du fil) ---

    /// Mes groupes d'intérêts : un nom et des hashtags, pour filtrer mon fil.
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

    // --- Ce que je diffuse ---

    /// Mes posts actuellement publiés sur ce canal (ce que je diffuse dans son salon).
    pub fn publications(&self, canal: &Canal) -> Resultat<Vec<PublicationSujet>> {
        if self.en_pause()? {
            return Ok(vec![]);
        }
        let limite = maintenant_ms().saturating_sub(DUREE_VIE_MS);
        let parrainages = self.parrainages_recus()?;
        let mut liste = Vec::new();
        for post in self.mes_posts()? {
            let statut = self.depot.statut(&post.id())?;
            let vitrine = statut == Some(Statut::Vitrine);
            let vivant = vitrine || (statut == Some(Statut::Actif) && post.contenu.horodatage >= limite);
            let audience = &post.contenu.audience;
            let dedans = match canal {
                Canal::Sujet(s) => audience.sujets.contains(s),
                Canal::Quartier => audience.publie_au_quartier() && !post.est_relais(),
            };
            if vivant && dedans {
                liste.push(PublicationSujet {
                    post,
                    parrainages: parrainages.clone(),
                    vitrine,
                });
            }
        }
        Ok(liste)
    }

    pub fn publications_sujet(&self, sujet: &str) -> Resultat<Vec<PublicationSujet>> {
        self.publications(&Canal::Sujet(sujet.to_string()))
    }

    /// Les sujets sur lesquels je publie en ce moment (pour l'annuaire des sujets).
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

    // --- Ce que je reçois ---

    pub fn integrer_sujet(
        &mut self,
        sujet: &str,
        auteur: CleAuteur,
        publications: Vec<PublicationSujet>,
    ) -> Resultat<Bilan> {
        self.integrer_canal(&Canal::Sujet(sujet.to_string()), auteur, publications)
    }

    /// Intègre ce qu'un auteur publie actuellement sur un canal que je suis.
    /// Seuls les auteurs parrainés sont acceptés ; ce qu'il ne publie plus disparaît.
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
            return Ok(bilan); // mes contacts passent par leur manifeste
        }
        let dans_canal = |p: &Post| match canal {
            Canal::Sujet(s) => p.contenu.audience.sujets.contains(s),
            Canal::Quartier => p.contenu.audience.publie_au_quartier(),
        };
        let mut memo = self.memo_inconnu(&auteur)?.unwrap_or_default();
        let mut ids = Vec::new();
        for publication in publications {
            let post = publication.post;
            let parraine = publication
                .parrainages
                .iter()
                .any(|p| p.contenu.filleul == auteur && p.verifier().is_ok());
            if post.contenu.auteur != auteur
                || !parraine
                || !dans_canal(&post)
                || post.verifier().is_err()
                || !self.admis_par_canal(&post)?
            {
                bilan.rejetes += 1;
                continue;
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
            }
        }
        if !memo.parrains.is_empty() {
            self.depot
                .definir_reglage(&cle_auteur_sujet(&auteur), Some(&postcard::to_stdvec(&memo)?))?;
        }
        Ok(bilan)
    }

    // --- Vitrines ---

    /// Les posts actuels d'une personne (contact ou voisin), du plus récent au plus ancien.
    pub fn posts_de(&self, cle: &CleAuteur) -> Resultat<Vec<Post>> {
        Ok(self
            .depot
            .posts(usize::MAX)?
            .into_iter()
            .filter(|p| p.contenu.auteur == *cle)
            .collect())
    }

    /// La vitrine d'une personne : ce qu'elle a choisi de garder en avant.
    pub fn vitrine_de(&self, cle: &CleAuteur) -> Resultat<Vec<Post>> {
        let mut liste = Vec::new();
        for post in self.posts_de(cle)? {
            if self.en_vitrine(&post)? {
                liste.push(post);
            }
        }
        Ok(liste)
    }

    /// La rue centrale : toutes les vitrines que je connais, contacts et voisins du quartier.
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
