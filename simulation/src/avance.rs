//! New in 0.5 on the simulation side: languages (interface/publication language and feed
//! filter) and the advanced publications — discussions, articles, votations — unlocked by score.

use noyau::{Audience, DroitAvance, Genre, Langue, Post, Resultat};

use crate::{extrait, GenreEvenement, Monde};

/// How a publication's kind is shown.
#[derive(Clone, Debug, PartialEq)]
pub enum VueGenre {
    Post,
    Discussion {
        titre: String,
        reponses: Vec<VueReponse>,
    },
    /// A reply whose discussion this person does not have.
    Reponse,
    Article {
        titre: String,
    },
    Votation(VueVotation),
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueReponse {
    pub auteur: String,
    pub auteur_personne: Option<usize>,
    pub texte: String,
    pub horodatage: u64,
    pub de_moi: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueVotation {
    pub options: Vec<String>,
    pub cloture: u64,
    pub cloturee: bool,
    pub votants: usize,
    /// Votes per option, only once closed.
    pub voix: Vec<usize>,
    pub mon_choix: Option<u8>,
    /// My ballot is missing from the author's signed result.
    pub mon_bulletin_omis: bool,
}

impl Monde {
    pub fn langue(&self, personne: usize) -> Langue {
        self.compte(personne).langue().unwrap_or_default()
    }

    /// The language this person writes in (default language of their publications).
    pub fn definir_langue(&mut self, personne: usize, langue: Langue) -> Resultat<()> {
        self.compte_mut(personne).definir_langue(langue)
    }

    pub fn filtre_langues(&self, personne: usize) -> Vec<Langue> {
        self.compte(personne).filtre_langues().unwrap_or_default()
    }

    pub fn definir_filtre_langues(&mut self, personne: usize, langues: &[Langue]) -> Resultat<()> {
        self.compte_mut(personne).definir_filtre_langues(langues)
    }

    pub fn droits_avances(&self, personne: usize) -> Vec<DroitAvance> {
        self.appliquer_heure();
        self.compte(personne).droits_avances().unwrap_or_default()
    }

    fn noter_publication(&mut self, personne: usize, genre: &str, texte: &str, pour: &Audience) {
        let nom = self.personnes[personne].prenom.clone();
        self.noter(
            GenreEvenement::Publication,
            format!("{nom} ouvre {genre} « {} » pour : {}.", extrait(texte), pour.decrire()),
        );
    }

    pub fn publier_discussion(
        &mut self,
        personne: usize,
        titre: &str,
        texte: &str,
        audience: Audience,
    ) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        self.compte_mut(personne)
            .publier_discussion(titre, texte, audience.clone())?;
        self.noter_publication(personne, "une discussion", titre, &audience);
        Ok(())
    }

    pub fn publier_article(&mut self, personne: usize, titre: &str, texte: &str, audience: Audience) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        self.compte_mut(personne)
            .publier_article(titre, texte, None, true, audience.clone())?;
        self.noter_publication(personne, "un article", titre, &audience);
        Ok(())
    }

    pub fn publier_votation(
        &mut self,
        personne: usize,
        question: &str,
        options: &[&str],
        duree_jours: u64,
        audience: Audience,
    ) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        self.compte_mut(personne)
            .publier_votation(question, options, duree_jours, audience.clone())?;
        self.noter_publication(personne, "une votation", question, &audience);
        Ok(())
    }

    pub fn repondre_discussion(&mut self, personne: usize, id: &str, texte: &str) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        let discussion = self.trouver(personne, id)?;
        self.compte_mut(personne).repondre_discussion(&discussion, texte)?;
        let nom = self.personnes[personne].prenom.clone();
        self.noter(
            GenreEvenement::Publication,
            format!("{nom} répond dans une discussion : « {} ».", extrait(texte)),
        );
        Ok(())
    }

    pub fn voter_votation(&mut self, personne: usize, id: &str, choix: u8) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        let votation = self.trouver(personne, id)?;
        self.compte_mut(personne).voter(&votation, choix)?;
        let nom = self.personnes[personne].prenom.clone();
        self.noter(
            GenreEvenement::Information,
            format!("{nom} vote (bulletin signé, remis à l'autrice ou l'auteur à la prochaine synchro)."),
        );
        Ok(())
    }

    /// Kind of a publication as seen by `personne` (replies and ballots included).
    pub(crate) fn vue_genre(&self, personne: usize, racine: &Post) -> VueGenre {
        let compte = self.compte(personne);
        match &racine.contenu.genre {
            Genre::Post => VueGenre::Post,
            Genre::Reponse { .. } => VueGenre::Reponse,
            Genre::Article { titre } => VueGenre::Article { titre: titre.clone() },
            Genre::Discussion { titre } => VueGenre::Discussion {
                titre: titre.clone(),
                reponses: compte
                    .reponses(&racine.id())
                    .unwrap_or_default()
                    .iter()
                    .map(|r| VueReponse {
                        auteur: r.contenu.nom_auteur.clone(),
                        auteur_personne: self.personne_de_cle(&r.contenu.auteur),
                        texte: r.contenu.texte.clone(),
                        horodatage: r.contenu.horodatage,
                        de_moi: r.contenu.auteur == compte.cle(),
                    })
                    .collect(),
            },
            Genre::Votation { .. } => match compte.resultats(racine) {
                Ok(r) => VueGenre::Votation(VueVotation {
                    options: r.options,
                    cloture: r.cloture,
                    cloturee: r.cloturee,
                    votants: r.votants,
                    voix: r.voix,
                    mon_choix: r.mon_choix,
                    mon_bulletin_omis: r.mon_bulletin_omis,
                }),
                Err(_) => VueGenre::Post,
            },
        }
    }

    /// Replies are shown inside their discussion; only orphan replies stay in the feed.
    pub(crate) fn reponse_rangee(&self, personne: usize, post: &Post) -> bool {
        match &post.contenu.genre {
            Genre::Reponse { discussion } => self.compte(personne).depot().post(discussion).ok().flatten().is_some(),
            _ => false,
        }
    }

    /// Simulation only: as if this person had a long history in the network, both on their
    /// own screen (local score) and in everyone else's eyes (the observed score that decides
    /// whether their advanced publications are accepted, P0-5).
    pub fn donner_historique(&mut self, personne: usize, points: i64) {
        let _ = self.compte_mut(personne).regler_points_simulation(points);
        let cle = self.compte(personne).cle();
        for autre in 0..self.personnes.len() {
            if autre != personne {
                let _ = self.compte_mut(autre).regler_historique_simulation(&cle, points);
            }
        }
    }

    /// Gives the demo world some history: experienced members, several languages,
    /// and one publication of each advanced kind.
    pub(crate) fn ajouter_publications_avancees(&mut self) {
        use crate::qui::*;
        use noyau::Groupe;
        self.donner_historique(ALICE, 150);
        self.donner_historique(EMMA, 45);
        self.donner_historique(DAVID, 320);
        let _ = self.definir_langue(FARID, Langue::Allemand);
        let _ = self.definir_langue(GAELLE, Langue::Italien);
        let _ = self.definir_langue(DAVID, Langue::SuisseAllemand);
        let _ = self.definir_langue(HUGO, Langue::Anglais);
        let _ = self.publier(
            FARID,
            "Wer kommt am Samstag zum Rust-Treffen in Lausanne? #rust",
            None,
            true,
            Audience::sujets(&["rust"]),
        );
        let _ = self.publier(
            GAELLE,
            "Sabato laboratorio di ceramica aperto a tutti, anche ai bambini. #céramique",
            None,
            true,
            Audience::sujets(&["céramique"]),
        );
        let _ = self.publier(
            DAVID,
            "Wär chunnt am Sunntig mit go fötele am Lac? #photo",
            None,
            true,
            Audience::sujets(&["photo"]),
        );
        let _ = self.publier(
            HUGO,
            "Anyone up for a bike ride along the lake this weekend?",
            None,
            true,
            Audience::tous(),
        );
        let _ = self.publier_discussion(
            EMMA,
            "Échange de semis au printemps",
            "On organise une bourse aux semis dans le quartier ? Dites ce que vous pourriez apporter. #potager",
            Audience::sujets(&["potager"]),
        );
        let _ = self.publier_article(
            ALICE,
            "Le marché de Lausanne, côté producteurs",
            "Chaque samedi, une quarantaine de producteurs s'installent entre la Riponne et la Palud. \
             J'ai passé une matinée avec trois d'entre eux pour comprendre comment ils fixent leurs prix, \
             ce qui a changé depuis dix ans et pourquoi ils tiennent tant à la vente directe.\n\n\
             Le maraîcher de Cheseaux commence à quatre heures. La fromagère de la Vallée de Joux \
             vend surtout aux habitués. Le jeune apiculteur de Savigny, lui, a trouvé la moitié de \
             ses clients grâce au bouche-à-oreille entre voisins.",
            Audience::tous(),
        );
        let _ = self.publier_votation(
            ALICE,
            "Installer un banc sous le tilleul de la place ?",
            &["Oui", "Non", "Ailleurs"],
            5,
            Audience::cercle(Groupe::Voisins, 2),
        );
    }
}
