//! Advanced publications: discussions, articles and votations.
//!
//! *You can do more when you do well*: these kinds are unlocked by the experience score
//! tier (`Palier`) and limited per rolling week, so that people use them deliberately.
//! See `docs/CONCEPT.md` for the product rules and `Palier::quota_hebdo` for the numbers.
//!
//! - A **discussion** opens a thread; anyone who receives it may reply with short replies
//!   (`Genre::Reponse`), at most `REPONSES_PAR_DISCUSSION` per person.
//! - An **article** is a long text with a title; it lives 30 days.
//! - A **votation** asks a question to an audience chosen by the author. Each person casts one
//!   signed ballot (`Bulletin`), carried by the usual synchronisation like a direct message:
//!   the voter hands it to the author, the author passes all ballots on to the audience.
//!   Nobody can forge a ballot; results are shown only once the votation is closed.
//! - At closing, the author signs the list of the ballots counted (`ResultatSigne`, the
//!   fingerprints of the ballots). Every voter checks that their own ballot is in it and the
//!   interfaces warn when one is missing; ballots not listed are not counted. The author only
//!   accepts ballots from contacts inside the votation's audience (security brief P1-2).
//!
//! Prototype: replies travel to the replier's own contacts (and the discussion's topics or
//! radius); a dedicated gossip room per discussion will come with the real network.

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::depot::Statut;
use crate::limites::{FENETRE_QUOTA_MS, REPONSES_PAR_DISCUSSION};
use crate::post::{Brouillon, Genre, GenreAvance};
use crate::score::{Action, Palier};
use crate::{maintenant_ms, Audience, CleAuteur, Compte, Erreur, Media, Post, Resultat};

const PREFIXE_QUOTA: &str = "quota:";
const PREFIXE_BULLETINS: &str = "bulletins:";
const PREFIXE_RESULTAT: &str = "resultat:";
const JOUR_MS: u64 = 24 * 3600 * 1000;

/// What the person may publish right now, for one advanced kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroitAvance {
    pub genre: GenreAvance,
    /// Allowed per rolling week at the current tier (0 = not unlocked yet).
    pub quota: usize,
    /// Already published during the last 7 days.
    pub utilises: usize,
    /// Tier from which this kind is available.
    pub palier_requis: Palier,
    /// For a not-yet-unlocked kind: points still missing.
    pub points_manquants: i64,
}

impl DroitAvance {
    pub fn restants(&self) -> usize {
        self.quota.saturating_sub(self.utilises)
    }
}

/// The signed part of a ballot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuBulletin {
    /// Id of the votation.
    pub votation: String,
    pub auteur_votation: CleAuteur,
    pub votant: CleAuteur,
    /// Index of the chosen option.
    pub choix: u8,
    pub horodatage: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bulletin {
    pub contenu: ContenuBulletin,
    pub signature: Signature,
}

impl Bulletin {
    pub fn verifier(&self) -> Resultat<()> {
        self.contenu
            .votant
            .verifier_avec_contexte(crate::identite::contexte::BULLETIN, &self.contenu, &self.signature)
    }
}

/// Fingerprint of a ballot, as listed in a signed result.
pub fn empreinte_bulletin(b: &Bulletin) -> [u8; 32] {
    *blake3::hash(&postcard::to_stdvec(b).unwrap_or_default()).as_bytes()
}

/// What the author signs at closing: the ballots counted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuResultat {
    pub votation: String,
    pub auteur: CleAuteur,
    pub cloture: u64,
    /// Fingerprints of the ballots counted, sorted.
    pub bulletins: Vec<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatSigne {
    pub contenu: ContenuResultat,
    pub signature: Signature,
}

impl ResultatSigne {
    pub fn verifier(&self) -> Resultat<()> {
        self.contenu
            .auteur
            .verifier_avec_contexte(crate::identite::contexte::RESULTAT, &self.contenu, &self.signature)
    }
}

/// Count of a votation, as one device sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resultats {
    pub question: String,
    pub options: Vec<String>,
    pub cloture: u64,
    pub cloturee: bool,
    /// Number of ballots known.
    pub votants: usize,
    /// Votes per option; empty while the votation is open (no bandwagon effect).
    pub voix: Vec<usize>,
    /// My own choice, if I voted.
    pub mon_choix: Option<u8>,
    /// The count comes from the author's signed result (or I am the author).
    pub verifie: bool,
    /// Valid ballots I know of that the author's signed result leaves out.
    pub bulletins_omis: usize,
    /// My own ballot is missing from the author's signed result.
    pub mon_bulletin_omis: bool,
}

fn options_et_cloture(votation: &Post) -> Resultat<(&Vec<String>, u64)> {
    match &votation.contenu.genre {
        Genre::Votation { options, cloture } => Ok((options, *cloture)),
        _ => Err(Erreur::Refus("ce n'est pas une votation".into())),
    }
}

impl Compte {
    // --- Rights and quotas ---

    fn quota_utilise(&self, genre: GenreAvance) -> Resultat<Vec<u64>> {
        let limite = maintenant_ms().saturating_sub(FENETRE_QUOTA_MS);
        let tous: Vec<u64> = self
            .depot
            .reglage(&format!("{PREFIXE_QUOTA}{genre:?}"))?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default();
        Ok(tous.into_iter().filter(|t| *t >= limite).collect())
    }

    fn noter_quota(&mut self, genre: GenreAvance) -> Resultat<()> {
        let mut liste = self.quota_utilise(genre)?;
        liste.push(maintenant_ms());
        self.depot.definir_reglage(
            &format!("{PREFIXE_QUOTA}{genre:?}"),
            Some(&postcard::to_stdvec(&liste)?),
        )
    }

    /// Rights for the three advanced kinds, at my current tier.
    pub fn droits_avances(&self) -> Resultat<Vec<DroitAvance>> {
        let score = self.score()?;
        let palier = score.niveau();
        GenreAvance::TOUS
            .into_iter()
            .map(|genre| {
                let requis = Palier::deverrouille(genre);
                Ok(DroitAvance {
                    genre,
                    quota: palier.quota_hebdo(genre),
                    utilises: self.quota_utilise(genre)?.len(),
                    palier_requis: requis,
                    points_manquants: (requis.seuil() - score.points).max(0),
                })
            })
            .collect()
    }

    /// Checks that I may publish one more of this kind now.
    pub fn peut_publier(&self, genre: GenreAvance) -> Resultat<()> {
        self.verifier_pas_bloque()?;
        let droit = self
            .droits_avances()?
            .into_iter()
            .find(|d| d.genre == genre)
            .expect("all kinds are listed");
        if droit.quota == 0 {
            return Err(Erreur::Refus(format!(
                "débloqué au palier « {} » : encore {} points",
                droit.palier_requis.nom(),
                droit.points_manquants
            )));
        }
        if droit.restants() == 0 {
            return Err(Erreur::Refus(format!(
                "quota atteint : {} par semaine à votre palier",
                droit.quota
            )));
        }
        if genre == GenreAvance::Votation {
            let ouvertes = self.votations_ouvertes()?.len();
            if ouvertes >= self.score()?.niveau().votations_ouvertes_max() {
                return Err(Erreur::Refus(format!(
                    "déjà {ouvertes} votation(s) en cours : attendez qu'elle se termine"
                )));
            }
        }
        Ok(())
    }

    fn publier_genre(
        &mut self,
        texte: &str,
        media: Option<Media>,
        relayable: bool,
        audience: Audience,
        genre: Genre,
    ) -> Resultat<Post> {
        let avance = genre.avance();
        if let Some(g) = avance {
            self.peut_publier(g)?;
        } else {
            self.verifier_pas_bloque()?;
        }
        self.verifier_publication_point(&audience)?;
        let brouillon = Brouillon {
            texte,
            media,
            relayable,
            audience,
            remplace: None,
            langue: Some(self.langue()?),
            genre,
        };
        let post = Post::creer(&self.identite, self.prochaine_sequence()?, brouillon)?;
        self.enregistrer_le_mien(&post, Statut::Actif)?;
        if let Some(g) = avance {
            self.noter_quota(g)?;
        }
        self.gagner(Action::Publier)?;
        Ok(post)
    }

    // --- Discussions ---

    pub fn publier_discussion(&mut self, titre: &str, texte: &str, audience: Audience) -> Resultat<Post> {
        let genre = Genre::Discussion {
            titre: titre.trim().to_string(),
        };
        self.publier_genre(texte, None, true, audience, genre)
    }

    /// Replies in a discussion I received (or opened).
    pub fn repondre_discussion(&mut self, discussion: &Post, texte: &str) -> Resultat<Post> {
        let racine = discussion.racine();
        if !matches!(racine.contenu.genre, Genre::Discussion { .. }) {
            return Err(Erreur::Refus("ce n'est pas une discussion".into()));
        }
        let id = racine.id();
        let miennes = self
            .reponses(&id)?
            .iter()
            .filter(|r| r.contenu.auteur == self.cle())
            .count();
        if miennes >= REPONSES_PAR_DISCUSSION {
            return Err(Erreur::Refus(format!(
                "{REPONSES_PAR_DISCUSSION} réponses au plus par personne dans une discussion"
            )));
        }
        // The reply follows the discussion's topics and radius; circles belong to its author.
        let audience = Audience {
            cercles: vec![],
            rayon_km: racine.contenu.audience.rayon_km,
            sujets: racine.contenu.audience.sujets.clone(),
            points: racine.contenu.audience.points.clone(),
        };
        self.publier_genre(texte, None, false, audience, Genre::Reponse { discussion: id })
    }

    /// Known replies to a discussion, oldest first.
    pub fn reponses(&self, discussion: &str) -> Resultat<Vec<Post>> {
        let mut liste: Vec<Post> = self
            .depot
            .posts(usize::MAX)?
            .into_iter()
            .filter(|p| matches!(&p.contenu.genre, Genre::Reponse { discussion: d } if d == discussion))
            .collect();
        liste.sort_by_key(|p| p.contenu.horodatage);
        Ok(liste)
    }

    // --- Articles ---

    pub fn publier_article(
        &mut self,
        titre: &str,
        texte: &str,
        media: Option<Media>,
        relayable: bool,
        audience: Audience,
    ) -> Resultat<Post> {
        let genre = Genre::Article {
            titre: titre.trim().to_string(),
        };
        self.publier_genre(texte, media, relayable, audience, genre)
    }

    // --- Votations ---

    /// Asks a question to the chosen audience, open for `duree_jours` (1 to 14).
    pub fn publier_votation(
        &mut self,
        question: &str,
        options: &[&str],
        duree_jours: u64,
        audience: Audience,
    ) -> Resultat<Post> {
        let genre = Genre::Votation {
            options: options.iter().map(|o| o.trim().to_string()).collect(),
            cloture: maintenant_ms() + duree_jours * JOUR_MS,
        };
        self.publier_genre(question, None, false, audience, genre)
    }

    /// My votations still open.
    pub fn votations_ouvertes(&self) -> Resultat<Vec<Post>> {
        let maintenant = maintenant_ms();
        Ok(self
            .mes_posts()?
            .into_iter()
            .filter(|p| matches!(p.contenu.genre, Genre::Votation { cloture, .. } if cloture > maintenant))
            .collect())
    }

    fn bulletins(&self, votation: &str) -> Resultat<Vec<Bulletin>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_BULLETINS}{votation}"))?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    fn enregistrer_bulletins(&mut self, votation: &str, bulletins: &[Bulletin]) -> Resultat<()> {
        self.depot.definir_reglage(
            &format!("{PREFIXE_BULLETINS}{votation}"),
            Some(&postcard::to_stdvec(bulletins)?),
        )
    }

    /// Casts my vote. One vote per person, before closing; it cannot be changed.
    pub fn voter(&mut self, votation: &Post, choix: u8) -> Resultat<Bulletin> {
        self.verifier_pas_bloque()?;
        let (options, cloture) = options_et_cloture(votation)?;
        if maintenant_ms() > cloture {
            return Err(Erreur::Refus("la votation est close".into()));
        }
        if choix as usize >= options.len() {
            return Err(Erreur::Refus("choix invalide".into()));
        }
        let id = votation.id();
        if self.depot.post(&id)?.is_none() {
            return Err(Erreur::Refus("cette votation ne vous est pas adressée".into()));
        }
        let mut bulletins = self.bulletins(&id)?;
        if bulletins.iter().any(|b| b.contenu.votant == self.cle()) {
            return Err(Erreur::Refus("vous avez déjà voté".into()));
        }
        let contenu = ContenuBulletin {
            votation: id.clone(),
            auteur_votation: votation.contenu.auteur,
            votant: self.cle(),
            choix,
            horodatage: maintenant_ms(),
        };
        let signature = self.identite.signer_avec_contexte(crate::identite::contexte::BULLETIN, &contenu)?;
        let bulletin = Bulletin { contenu, signature };
        bulletins.push(bulletin.clone());
        self.enregistrer_bulletins(&id, &bulletins)?;
        Ok(bulletin)
    }

    /// The count as this device knows it. Votes per option only once closed; then, for
    /// someone else's votation, only the ballots listed in the author's signed result count.
    pub fn resultats(&self, votation: &Post) -> Resultat<Resultats> {
        let (options, cloture) = options_et_cloture(votation)?;
        let id = votation.id();
        let bulletins = self.bulletins(&id)?;
        let cloturee = maintenant_ms() > cloture;
        let auteur = votation.contenu.auteur == self.cle();
        let signe = if auteur { None } else { self.resultat_recu(&id)? };
        let liste: Option<Vec<[u8; 32]>> = signe.map(|r| r.contenu.bulletins);
        let compte = |b: &Bulletin| liste.as_ref().is_none_or(|l| l.contains(&empreinte_bulletin(b)));
        let mut voix = vec![0; options.len()];
        let mut votants = 0;
        let mut omis = 0;
        for b in &bulletins {
            if compte(b) {
                votants += 1;
                if let Some(v) = voix.get_mut(b.contenu.choix as usize) {
                    *v += 1;
                }
            } else {
                omis += 1;
            }
        }
        let mien = bulletins.iter().find(|b| b.contenu.votant == self.cle());
        Ok(Resultats {
            question: votation.contenu.texte.clone(),
            options: options.clone(),
            cloture,
            cloturee,
            votants,
            voix: if cloturee { voix } else { vec![] },
            mon_choix: mien.map(|b| b.contenu.choix),
            verifie: auteur || liste.is_some(),
            bulletins_omis: omis,
            mon_bulletin_omis: liste.is_some() && mien.is_some_and(|b| !compte(b)),
        })
    }

    fn resultat_recu(&self, votation: &str) -> Resultat<Option<ResultatSigne>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_RESULTAT}{votation}"))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// Signed results of my closed votations that this requester can see.
    pub fn resultats_pour(&self, demandeur: &CleAuteur) -> Resultat<Vec<ResultatSigne>> {
        let Some(contact) = self.depot.contact(demandeur)? else {
            return Ok(vec![]);
        };
        let maintenant = maintenant_ms();
        let mut sortie = Vec::new();
        for post in self.mes_posts()? {
            let Genre::Votation { cloture, .. } = post.contenu.genre else {
                continue;
            };
            if cloture >= maintenant || !self.visible_pour(&post, &contact)? {
                continue;
            }
            let mut empreintes: Vec<[u8; 32]> = self.bulletins(&post.id())?.iter().map(empreinte_bulletin).collect();
            empreintes.sort();
            let contenu = ContenuResultat {
                votation: post.id(),
                auteur: self.cle(),
                cloture,
                bulletins: empreintes,
            };
            let signature = self
                .identite
                .signer_avec_contexte(crate::identite::contexte::RESULTAT, &contenu)?;
            sortie.push(ResultatSigne { contenu, signature });
        }
        Ok(sortie)
    }

    /// Signed results received from `de` (the author), kept for the voters' check.
    /// The first valid result received for a votation is kept: an author cannot quietly
    /// replace it later.
    pub(crate) fn recevoir_resultats(&mut self, de: &CleAuteur, resultats: Vec<ResultatSigne>) -> Resultat<usize> {
        let mut nouveaux = 0;
        for r in resultats {
            let c = &r.contenu;
            if c.auteur != *de || r.verifier().is_err() || self.resultat_recu(&c.votation)?.is_some() {
                continue;
            }
            let Some(votation) = self.depot.post(&c.votation)? else {
                continue;
            };
            match options_et_cloture(&votation) {
                Ok((_, cloture)) if votation.contenu.auteur == *de && cloture == c.cloture => {}
                _ => continue,
            }
            self.depot
                .definir_reglage(&format!("{PREFIXE_RESULTAT}{}", c.votation), Some(&postcard::to_stdvec(&r)?))?;
            nouveaux += 1;
        }
        Ok(nouveaux)
    }

    /// Signed results I received for votations by `auteur` (passed on by a personal node).
    pub(crate) fn resultats_recus_de(&self, auteur: &CleAuteur) -> Resultat<Vec<ResultatSigne>> {
        let mut sortie = Vec::new();
        for post in self.depot.posts(usize::MAX)? {
            if post.contenu.auteur == *auteur && matches!(post.contenu.genre, Genre::Votation { .. }) {
                sortie.extend(self.resultat_recu(&post.id())?);
            }
        }
        Ok(sortie)
    }

    /// Ballots to hand to this requester during synchronisation: my votes on its
    /// votations, and, on my own votations it can see, every ballot I collected.
    pub fn bulletins_pour(&self, demandeur: &CleAuteur) -> Resultat<Vec<Bulletin>> {
        let mut sortie = Vec::new();
        for post in self.depot.posts(usize::MAX)? {
            if !matches!(post.contenu.genre, Genre::Votation { .. }) {
                continue;
            }
            let id = post.id();
            if post.contenu.auteur == *demandeur {
                sortie.extend(
                    self.bulletins(&id)?
                        .into_iter()
                        .filter(|b| b.contenu.votant == self.cle()),
                );
            } else if post.contenu.auteur == self.cle() {
                let visible = match self.depot.contact(demandeur)? {
                    Some(contact) => self.visible_pour(&post, &contact)?,
                    None => false,
                };
                if visible {
                    sortie.extend(self.bulletins(&id)?);
                }
            }
        }
        Ok(sortie)
    }

    /// Files ballots received from `de`. Each is verified: signature, known votation,
    /// valid choice, cast before closing; only the voter or the votation's author may hand it over.
    pub(crate) fn recevoir_bulletins(&mut self, de: &CleAuteur, bulletins: Vec<Bulletin>) -> Resultat<usize> {
        let mut nouveaux = 0;
        for b in bulletins {
            let c = &b.contenu;
            if b.verifier().is_err() || (c.votant != *de && c.auteur_votation != *de) {
                continue;
            }
            let Some(votation) = self.depot.post(&c.votation)? else {
                continue;
            };
            let Ok((options, cloture)) = options_et_cloture(&votation) else {
                continue;
            };
            if votation.contenu.auteur != c.auteur_votation
                || c.choix as usize >= options.len()
                || c.horodatage > cloture
            {
                continue;
            }
            // On my own votation: only from the voter, a contact inside the audience (P1-2).
            if c.auteur_votation == self.cle() {
                let dans_l_audience = match self.depot.contact(&c.votant)? {
                    Some(contact) => c.votant == *de && self.visible_pour(&votation, &contact)?,
                    None => false,
                };
                if !dans_l_audience {
                    continue;
                }
            }
            let mut liste = self.bulletins(&c.votation)?;
            if liste.iter().any(|x| x.contenu.votant == c.votant) {
                continue;
            }
            let id = c.votation.clone();
            liste.push(b);
            self.enregistrer_bulletins(&id, &liste)?;
            nouveaux += 1;
        }
        Ok(nouveaux)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::depot::StockageMemoire;
    use crate::horloge::regler_heure_simulee;
    use crate::{Groupe, Langue};

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap()
    }

    fn se_connaitre(a: &mut Compte, b: &mut Compte) {
        let ia = a.invitation(None).unwrap();
        let ib = b.invitation(None).unwrap();
        a.ajouter_contact(&ib).unwrap();
        b.ajouter_contact(&ia).unwrap();
        // Advanced publications are checked by the receiver (P0-5): give each a history in
        // the other's eyes, as if they had known each other for long.
        let (ca, cb) = (a.cle(), b.cle());
        a.regler_historique_simulation(&cb, 300).unwrap();
        b.regler_historique_simulation(&ca, 300).unwrap();
    }

    /// `lecteur` fetches what `auteur` serves.
    fn synchroniser(lecteur: &mut Compte, auteur: &Compte) {
        let demande = lecteur.demande(auteur.cle(), b"srv", b"moi").unwrap();
        let reponse = auteur.repondre(&demande, b"srv", b"moi");
        lecteur.integrer(auteur.cle(), reponse).unwrap();
    }

    fn donner_points(c: &mut Compte, points: i64) {
        let mut s = c.score().unwrap();
        s.points = points;
        c.enregistrer_score(&s).unwrap();
    }

    #[test]
    fn deverrouillage_par_palier_et_quotas() {
        regler_heure_simulee(Some(1_700_000_000_000));
        let mut alice = compte("Alice");
        assert!(alice
            .publier_discussion("Jardin partagé", "Qui en veut ?", Audience::tous())
            .is_err());

        donner_points(&mut alice, 25);
        alice
            .publier_discussion("Jardin partagé", "Qui en veut ?", Audience::tous())
            .unwrap();
        alice
            .publier_discussion("Fête du quartier", "Idées ?", Audience::tous())
            .unwrap();
        let refus = alice.publier_discussion("Encore", "Une de trop", Audience::tous());
        assert!(refus.is_err(), "2 discussions a week for a young linden");
        assert!(alice
            .publier_article("Titre", "Corps", None, true, Audience::tous())
            .is_err());

        // A week later the quota is free again.
        regler_heure_simulee(Some(1_700_000_000_000 + FENETRE_QUOTA_MS + 1));
        alice
            .publier_discussion("Encore", "La semaine suivante", Audience::tous())
            .unwrap();

        donner_points(&mut alice, 150);
        let article = alice
            .publier_article(
                "Le marché de Morges",
                &"Long texte. ".repeat(500),
                None,
                true,
                Audience::tous(),
            )
            .unwrap();
        assert!(article.contenu.texte.chars().count() > 500);
        assert!(alice
            .publier_article("Deuxième", "Non", None, true, Audience::tous())
            .is_err());
        regler_heure_simulee(None);
    }

    #[test]
    fn discussion_et_reponses() {
        regler_heure_simulee(Some(1_700_000_000_000));
        let mut alice = compte("Alice");
        let mut bob = compte("Bob");
        se_connaitre(&mut alice, &mut bob);
        donner_points(&mut alice, 25);
        let d = alice
            .publier_discussion("Pédibus", "On organise un pédibus pour l'école ?", Audience::tous())
            .unwrap();
        synchroniser(&mut bob, &alice);
        let recu = bob.depot.post(&d.id()).unwrap().expect("Bob received the discussion");
        let r = bob.repondre_discussion(&recu, "Oui, le mardi !").unwrap();
        assert!(matches!(&r.contenu.genre, Genre::Reponse { discussion } if *discussion == d.id()));
        synchroniser(&mut alice, &bob);
        assert_eq!(alice.reponses(&d.id()).unwrap().len(), 1);
        for _ in 1..REPONSES_PAR_DISCUSSION {
            bob.repondre_discussion(&recu, "encore").unwrap();
        }
        assert!(bob.repondre_discussion(&recu, "une de trop").is_err());
        regler_heure_simulee(None);
    }

    #[test]
    fn votation_signee_et_resultats_a_la_cloture() {
        let debut = 1_700_000_000_000;
        regler_heure_simulee(Some(debut));
        let mut alice = compte("Alice");
        let mut bob = compte("Bob");
        let mut carole = compte("Carole");
        se_connaitre(&mut alice, &mut bob);
        se_connaitre(&mut alice, &mut carole);
        alice.classer(&bob.cle(), Some(Groupe::Voisins), 1).unwrap();
        alice.classer(&carole.cle(), Some(Groupe::Voisins), 1).unwrap();
        assert!(alice
            .publier_votation("Trop tôt", &["Oui", "Non"], 3, Audience::tous())
            .is_err());
        donner_points(&mut alice, 120);
        let v = alice
            .publier_votation(
                "Installer un banc sous le tilleul ?",
                &["Oui", "Non", "Ailleurs"],
                3,
                Audience::cercle(Groupe::Voisins, 1),
            )
            .unwrap();
        assert!(alice
            .publier_votation("Une autre", &["Oui", "Non"], 3, Audience::tous())
            .is_err());
        assert!(alice.relayer(&v, "").is_err() || bob.peut_relayer(&v).is_err());

        synchroniser(&mut bob, &alice);
        synchroniser(&mut carole, &alice);
        let vb = bob.depot.post(&v.id()).unwrap().unwrap();
        bob.voter(&vb, 0).unwrap();
        assert!(bob.voter(&vb, 1).is_err(), "one vote only");
        let vc = carole.depot.post(&v.id()).unwrap().unwrap();
        carole.voter(&vc, 0).unwrap();

        // Ballots go to the author with the usual synchronisation.
        synchroniser(&mut alice, &bob);
        synchroniser(&mut alice, &carole);
        let ouverte = alice.resultats(&v).unwrap();
        assert_eq!(ouverte.votants, 2);
        assert!(ouverte.voix.is_empty(), "no counts while open");

        // After closing, everyone sees the count.
        regler_heure_simulee(Some(debut + 3 * JOUR_MS + 1000));
        assert!(bob.voter(&vb, 0).is_err());
        synchroniser(&mut bob, &alice);
        let fin = bob.resultats(&vb).unwrap();
        assert!(fin.cloturee);
        assert_eq!(fin.voix, vec![2, 0, 0]);
        assert_eq!(fin.mon_choix, Some(0));
        regler_heure_simulee(None);
    }

    /// Security brief P1-2: a ballot from someone outside the declared audience is not counted.
    #[test]
    fn bulletin_hors_audience_ignore() {
        let debut = 1_700_000_000_000;
        regler_heure_simulee(Some(debut));
        let (mut alice, mut bob, mut dave) = (compte("Alice"), compte("Bob"), compte("Dave"));
        se_connaitre(&mut alice, &mut bob);
        se_connaitre(&mut alice, &mut dave);
        alice.classer(&bob.cle(), Some(Groupe::Voisins), 1).unwrap();
        donner_points(&mut alice, 120);
        let v = alice
            .publier_votation("Un banc ?", &["Oui", "Non"], 3, Audience::cercle(Groupe::Voisins, 1))
            .unwrap();
        synchroniser(&mut bob, &alice);
        // Dave is not in the audience but got hold of the votation (screenshot, copy…).
        dave.depot.inserer_post(&v).unwrap();
        let vb = bob.depot.post(&v.id()).unwrap().unwrap();
        bob.voter(&vb, 0).unwrap();
        dave.voter(&v, 1).unwrap();
        synchroniser(&mut alice, &bob);
        synchroniser(&mut alice, &dave);
        assert_eq!(alice.resultats(&v).unwrap().votants, 1, "Dave's ballot is ignored");
        regler_heure_simulee(None);
    }

    /// Security brief P1-2: an author who leaves a ballot out of the count is caught by the voter.
    #[test]
    fn auteur_qui_omet_un_bulletin_est_detecte() {
        let debut = 1_700_000_000_000;
        regler_heure_simulee(Some(debut));
        let (mut alice, mut bob, mut carole) = (compte("Alice"), compte("Bob"), compte("Carole"));
        se_connaitre(&mut alice, &mut bob);
        se_connaitre(&mut alice, &mut carole);
        donner_points(&mut alice, 120);
        let v = alice
            .publier_votation("Fête le 1er août ?", &["Oui", "Non"], 3, Audience::tous())
            .unwrap();
        synchroniser(&mut bob, &alice);
        synchroniser(&mut carole, &alice);
        let vb = bob.depot.post(&v.id()).unwrap().unwrap();
        let vc = carole.depot.post(&v.id()).unwrap().unwrap();
        bob.voter(&vb, 0).unwrap();
        carole.voter(&vc, 1).unwrap();
        synchroniser(&mut alice, &bob);
        synchroniser(&mut alice, &carole);
        // A modified client drops Carole's ballot before closing.
        let gardes: Vec<Bulletin> = alice
            .bulletins(&v.id())
            .unwrap()
            .into_iter()
            .filter(|b| b.contenu.votant != carole.cle())
            .collect();
        alice.enregistrer_bulletins(&v.id(), &gardes).unwrap();
        regler_heure_simulee(Some(debut + 3 * JOUR_MS + 1000));
        synchroniser(&mut bob, &alice);
        synchroniser(&mut carole, &alice);
        let rb = bob.resultats(&vb).unwrap();
        assert!(rb.verifie && !rb.mon_bulletin_omis);
        assert_eq!(rb.voix, vec![1, 0]);
        let rc = carole.resultats(&vc).unwrap();
        assert!(rc.verifie, "Carole received the signed result");
        assert!(rc.mon_bulletin_omis, "and sees her ballot is missing from it");
        assert_eq!(rc.bulletins_omis, 1);
        regler_heure_simulee(None);
    }

    #[test]
    fn langue_annoncee_et_filtre_du_fil() {
        regler_heure_simulee(Some(1_700_000_000_000));
        let mut alice = compte("Alice");
        let mut bob = compte("Bob");
        se_connaitre(&mut alice, &mut bob);
        alice.publier("Bonjour à tous", None, true, Audience::tous()).unwrap();
        alice.definir_langue(Langue::Italien).unwrap();
        alice
            .publier("Buongiorno a tutti", None, true, Audience::tous())
            .unwrap();
        synchroniser(&mut bob, &alice);
        assert_eq!(bob.fil(10).unwrap().len(), 2, "all languages by default");
        bob.definir_filtre_langues(&[Langue::Italien]).unwrap();
        let fil = bob.fil(10).unwrap();
        assert_eq!(fil.len(), 1);
        assert_eq!(fil[0].langue(), Some(Langue::Italien));
        bob.definir_filtre_langues(&Langue::TOUTES).unwrap();
        assert!(bob.filtre_langues().unwrap().is_empty(), "all six = no filter");
        regler_heure_simulee(None);
    }
}
