//! What an account does with Tilo points: create them within its tier's quotas, revise, renew
//! and withdraw them, keep the points it scanned or received, and follow them as channels.
//!
//! Storage: every known point (mine and others') lives in the account's settings under
//! `point:<id>`, so both stores (memory and SQLite) keep them without a new table, and
//! backups and the personal node copy them like any other setting.
//!
//! Following a point = following a channel (`Canal::Point`): posts whose audience lists the
//! point (`Audience::point`) are accepted from its author, and, in an open place, from any
//! sponsored author. Revisions and withdrawals travel in the point's room (`EtatPoint`).
//!
//! Receivers enforce what they can see (security brief P0-5): at most
//! `POINTS_RECUS_SEMAINE_MAX` points of one kind per author and week, `POINTS_RECUS_ACTIFS_MAX`
//! live points per author, `VITRINE_POSTS_JOUR` shop window posts per day.

use serde::{Deserialize, Serialize};

use crate::depot::Liste;
use crate::limites::*;
use crate::points::{BrouillonPoint, GenrePoint, IdPoint, MotifRetrait, Point, PointPartage, RetraitPoint, TypePoint};
use crate::score::Palier;
use crate::{maintenant_ms, Audience, Compte, Erreur, Post, Resultat};

const PREFIXE_POINT: &str = "point:";
const REGLAGE_SUIVIS: &str = "points_suivis";
const REGLAGE_NUMERO: &str = "points_numero";
const PREFIXE_QUOTA: &str = "quota_point:";
const JOUR_MS: u64 = 24 * 3600 * 1000;

/// A point this device knows: its newest revision, and its withdrawal if any.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointConnu {
    pub partage: PointPartage,
    pub retrait: Option<RetraitPoint>,
    /// When this device first stored it.
    pub recu_le: u64,
}

impl PointConnu {
    pub fn point(&self) -> &Point {
        &self.partage.point
    }

    pub fn id(&self) -> IdPoint {
        self.partage.point.id()
    }

    /// Not expired and not withdrawn.
    pub fn vivant(&self, maintenant: u64) -> bool {
        self.retrait.is_none() && !self.partage.point.expire(maintenant)
    }
}

/// What travels in a point's room: its newest revision and its withdrawal, if any.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtatPoint {
    pub partage: PointPartage,
    pub retrait: Option<RetraitPoint>,
}

/// What I may create right now, for one kind of point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroitPoint {
    pub genre: TypePoint,
    /// Allowed per rolling week (0 = not unlocked yet).
    pub quota: usize,
    /// Created or renewed during the last 7 days.
    pub utilises: usize,
    /// Tier from which this kind is available.
    pub palier_requis: Palier,
    pub points_manquants: i64,
}

impl DroitPoint {
    pub fn restants(&self) -> usize {
        self.quota.saturating_sub(self.utilises)
    }
}

fn cle_point(id: &IdPoint) -> String {
    format!("{PREFIXE_POINT}{}", id.hex())
}

fn refus(texte: impl Into<String>) -> Erreur {
    Erreur::Refus(texte.into())
}

impl Compte {
    // --- Storage ---

    pub fn point(&self, id: &IdPoint) -> Resultat<Option<PointConnu>> {
        Ok(self
            .depot
            .reglage(&cle_point(id))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    fn enregistrer_point(&mut self, connu: &PointConnu) -> Resultat<()> {
        self.depot
            .definir_reglage(&cle_point(&connu.id()), Some(&postcard::to_stdvec(connu)?))
    }

    /// Every point this device knows (mine included), newest revision first.
    pub fn points_connus(&self) -> Resultat<Vec<PointConnu>> {
        let mut liste: Vec<PointConnu> = self
            .depot
            .reglages(PREFIXE_POINT)?
            .into_iter()
            .filter_map(|(_, b)| postcard::from_bytes(&b).ok())
            .collect();
        liste.sort_by_key(|p: &PointConnu| std::cmp::Reverse(p.point().contenu.horodatage));
        Ok(liste)
    }

    pub fn mes_points(&self) -> Resultat<Vec<PointConnu>> {
        let moi = self.cle();
        Ok(self
            .points_connus()?
            .into_iter()
            .filter(|p| p.point().contenu.auteur == moi)
            .collect())
    }

    fn mon_point(&self, id: &IdPoint) -> Resultat<PointConnu> {
        self.point(id)?
            .filter(|p| p.point().contenu.auteur == self.cle())
            .ok_or_else(|| refus("point introuvable"))
    }

    // --- Rights and quotas ---

    fn quota_point_utilise(&self, genre: TypePoint) -> Resultat<Vec<u64>> {
        let limite = maintenant_ms().saturating_sub(FENETRE_QUOTA_MS);
        let tous: Vec<u64> = self
            .depot
            .reglage(&format!("{PREFIXE_QUOTA}{genre:?}"))?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default();
        Ok(tous.into_iter().filter(|t| *t >= limite).collect())
    }

    fn noter_quota_point(&mut self, genre: TypePoint) -> Resultat<()> {
        let mut liste = self.quota_point_utilise(genre)?;
        liste.push(maintenant_ms());
        self.depot.definir_reglage(
            &format!("{PREFIXE_QUOTA}{genre:?}"),
            Some(&postcard::to_stdvec(&liste)?),
        )
    }

    /// Is this point created as a verified institution (my own domain, checked recently)?
    /// Institutions skip the score gate for places and questions (owner's decision 5).
    fn en_institution(&self, brouillon_domaine: Option<&str>, genre: TypePoint) -> Resultat<bool> {
        let institution = self.mon_institution()?;
        Ok(matches!(genre, TypePoint::Lieu | TypePoint::Question)
            && institution.is_some_and(|d| Some(d.as_str()) == brouillon_domaine))
    }

    /// Rights for every kind of point, at my current tier.
    pub fn droits_points(&self) -> Resultat<Vec<DroitPoint>> {
        let score = self.score()?;
        let palier = score.niveau();
        TypePoint::TOUS
            .into_iter()
            .map(|genre| {
                let requis = Palier::deverrouille_point(genre);
                Ok(DroitPoint {
                    genre,
                    quota: palier.quota_points_hebdo(genre),
                    utilises: self.quota_point_utilise(genre)?.len(),
                    palier_requis: requis,
                    points_manquants: (requis.seuil() - score.points).max(0),
                })
            })
            .collect()
    }

    /// My points still live.
    pub fn points_actifs(&self) -> Resultat<usize> {
        let maintenant = maintenant_ms();
        Ok(self.mes_points()?.iter().filter(|p| p.vivant(maintenant)).count())
    }

    /// Checks that I may create (or renew) one more point of this kind now.
    pub fn peut_creer_point(&self, genre: TypePoint, domaine: Option<&str>) -> Resultat<()> {
        self.verifier_pas_bloque()?;
        let actifs = self.points_actifs()?;
        if self.en_institution(domaine, genre)? {
            let utilises = self.quota_point_utilise(genre)?.len();
            if utilises >= INSTITUTION_POINTS_SEMAINE || actifs >= INSTITUTION_POINTS_ACTIFS_MAX {
                return Err(refus("quota de l'institution atteint"));
            }
            return Ok(());
        }
        let droit = self
            .droits_points()?
            .into_iter()
            .find(|d| d.genre == genre)
            .expect("all kinds are listed");
        if droit.quota == 0 {
            return Err(refus(format!(
                "débloqué au palier « {} » : encore {} points",
                droit.palier_requis.nom(),
                droit.points_manquants
            )));
        }
        if droit.restants() == 0 {
            return Err(refus(format!(
                "quota atteint : {} par semaine à votre palier",
                droit.quota
            )));
        }
        let max = self.score()?.niveau().points_actifs_max();
        if actifs >= max {
            return Err(refus(format!(
                "déjà {actifs} points en cours : {max} au plus à votre palier"
            )));
        }
        Ok(())
    }

    // --- My points ---

    /// The shared form of one of my points, with my current sponsorships.
    pub fn partage_point(&self, id: &IdPoint) -> Resultat<PointPartage> {
        let connu = self.mon_point(id)?;
        Ok(PointPartage::nouveau(
            connu.partage.point,
            &self.depot.parrainages_recus()?,
        ))
    }

    /// Creates and signs a new point (gated by tier and quotas).
    pub fn creer_point(&mut self, mut brouillon: BrouillonPoint) -> Resultat<PointPartage> {
        let genre = brouillon.genre.type_point();
        self.peut_creer_point(genre, brouillon.domaine.as_deref())?;
        if brouillon.langue.is_none() {
            brouillon.langue = Some(self.langue()?);
        }
        let numero: u64 = self
            .depot
            .reglage(REGLAGE_NUMERO)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or(0)
            + 1;
        let point = Point::signer(&self.identite, numero, 0, None, brouillon)?;
        self.depot
            .definir_reglage(REGLAGE_NUMERO, Some(&postcard::to_stdvec(&numero)?))?;
        let partage = PointPartage::nouveau(point, &self.depot.parrainages_recus()?);
        self.enregistrer_point(&PointConnu {
            partage: partage.clone(),
            retrait: None,
            recu_le: maintenant_ms(),
        })?;
        self.noter_quota_point(genre)?;
        // I follow my own point: posts I publish in its channel show in my feed as such.
        self.suivre_point(&partage.point.id(), true)?;
        Ok(partage)
    }

    /// A new revision of one of my points (same id, same kind, same expiry).
    pub fn reviser_point(&mut self, id: &IdPoint, mut brouillon: BrouillonPoint) -> Resultat<PointPartage> {
        let ancien = self.mon_point(id)?;
        let maintenant = maintenant_ms();
        if !ancien.vivant(maintenant) {
            return Err(refus("ce point est terminé"));
        }
        let contenu = &ancien.point().contenu;
        if brouillon.genre.type_point() != contenu.genre.type_point() {
            return Err(refus("un point ne change pas de genre"));
        }
        if let (GenrePoint::Question { options: a, .. }, GenrePoint::Question { options: b, .. }) =
            (&contenu.genre, &brouillon.genre)
        {
            if a != b {
                return Err(refus("les options d'une question ne changent pas"));
            }
        }
        brouillon.duree_ms = Some(contenu.expire_le.saturating_sub(maintenant));
        brouillon.langue = brouillon.langue.or(Some(contenu.langue));
        self.signer_revision(&ancien, brouillon)
    }

    /// Renews one of my points for a full lifetime again (counts in the weekly quota).
    pub fn renouveler_point(&mut self, id: &IdPoint) -> Resultat<PointPartage> {
        let ancien = self.mon_point(id)?;
        if ancien.retrait.is_some() {
            return Err(refus("ce point a été retiré"));
        }
        let c = ancien.point().contenu.clone();
        let genre = c.genre.type_point();
        self.verifier_pas_bloque()?;
        if !self.en_institution(c.domaine.as_deref(), genre)? {
            let droit = self
                .droits_points()?
                .into_iter()
                .find(|d| d.genre == genre)
                .expect("all kinds are listed");
            if droit.restants() == 0 {
                return Err(refus(format!(
                    "quota atteint : {} par semaine à votre palier",
                    droit.quota
                )));
            }
        }
        let brouillon = BrouillonPoint {
            titre: c.titre,
            texte: c.texte,
            genre: c.genre,
            zone: Some(c.zone),
            langue: Some(c.langue),
            duree_ms: None,
            media: c.media,
            domaine: c.domaine,
            boites: c.boites,
            miroir: c.miroir,
        };
        let partage = self.signer_revision(&ancien, brouillon)?;
        self.noter_quota_point(genre)?;
        Ok(partage)
    }

    fn signer_revision(&mut self, ancien: &PointConnu, brouillon: BrouillonPoint) -> Resultat<PointPartage> {
        let c = &ancien.point().contenu;
        let point = Point::signer(&self.identite, c.numero, c.revision + 1, Some(c.cree_le), brouillon)?;
        let partage = PointPartage::nouveau(point, &self.depot.parrainages_recus()?);
        self.enregistrer_point(&PointConnu {
            partage: partage.clone(),
            retrait: None,
            recu_le: ancien.recu_le,
        })?;
        Ok(partage)
    }

    /// Ends one of my points early (sold, found, withdrawn). The withdrawal travels in the
    /// point's room; a printed QR then shows "ended" to everyone who received it.
    pub fn retirer_point(&mut self, id: &IdPoint, motif: MotifRetrait) -> Resultat<RetraitPoint> {
        let mut connu = self.mon_point(id)?;
        let retrait = RetraitPoint::signer(&self.identite, *id, motif)?;
        connu.retrait = Some(retrait.clone());
        self.enregistrer_point(&connu)?;
        Ok(retrait)
    }

    // --- Points of others ---

    /// Keeps a point received (scanned, or from its room). Returns `true` if it is new or a
    /// newer revision. Refused: bad signature, expired, hidden author, a revision that changes
    /// kind or creation date, an author beyond the receiver-side caps.
    pub fn integrer_point(&mut self, partage: PointPartage) -> Resultat<bool> {
        partage.point.verifier()?;
        let mut partage = PointPartage::nouveau(partage.point.clone(), &partage.parrainages);
        partage.parrainages.retain(|p| p.verifier().is_ok());
        let point = &partage.point;
        let auteur = point.contenu.auteur;
        let maintenant = maintenant_ms();
        if point.expire(maintenant) || self.depot.liste(Liste::Masques)?.contains(&auteur) {
            return Ok(false);
        }
        let id = point.id();
        if let Some(mut ancien) = self.point(&id)? {
            let a = &ancien.point().contenu;
            if a.revision >= point.contenu.revision {
                return Ok(false);
            }
            if a.genre.type_point() != point.type_point() || a.cree_le != point.contenu.cree_le {
                return Err(refus("révision incohérente avec le point connu"));
            }
            ancien.partage = partage;
            self.enregistrer_point(&ancien)?;
            return Ok(true);
        }
        if auteur != self.cle() {
            let semaine = maintenant.saturating_sub(FENETRE_QUOTA_MS);
            let siens: Vec<PointConnu> = self
                .points_connus()?
                .into_iter()
                .filter(|p| p.point().contenu.auteur == auteur)
                .collect();
            let meme_genre = siens
                .iter()
                .filter(|p| p.point().type_point() == point.type_point() && p.point().contenu.cree_le >= semaine)
                .count();
            let vivants = siens.iter().filter(|p| p.vivant(maintenant)).count();
            if meme_genre >= POINTS_RECUS_SEMAINE_MAX || vivants >= POINTS_RECUS_ACTIFS_MAX {
                return Err(refus("trop de points de cet auteur"));
            }
        }
        self.enregistrer_point(&PointConnu {
            partage,
            retrait: None,
            recu_le: maintenant,
        })?;
        Ok(true)
    }

    /// Applies a withdrawal received for a point I know.
    pub fn integrer_retrait(&mut self, retrait: RetraitPoint) -> Resultat<bool> {
        retrait.verifier()?;
        let Some(mut connu) = self.point(&retrait.contenu.point)? else {
            return Ok(false);
        };
        if connu.point().contenu.auteur != retrait.contenu.auteur {
            return Err(refus("retrait signé par quelqu'un d'autre que l'auteur"));
        }
        if connu.retrait.is_some() {
            return Ok(false);
        }
        connu.retrait = Some(retrait);
        self.enregistrer_point(&connu)?;
        Ok(true)
    }

    /// What I pass on in a point's room.
    pub fn etat_point(&self, id: &IdPoint) -> Resultat<Option<EtatPoint>> {
        Ok(self.point(id)?.map(|c| EtatPoint {
            partage: c.partage,
            retrait: c.retrait,
        }))
    }

    /// Integrates the state of a point received from its room. Returns `true` if anything changed.
    pub fn integrer_etat_point(&mut self, etat: EtatPoint) -> Resultat<bool> {
        let mut change = self.integrer_point(etat.partage)?;
        if let Some(r) = etat.retrait {
            change |= self.integrer_retrait(r)?;
        }
        Ok(change)
    }

    // --- Following ---

    pub fn points_suivis(&self) -> Resultat<Vec<IdPoint>> {
        Ok(self
            .depot
            .reglage(REGLAGE_SUIVIS)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    /// Follows (or unfollows) a point I know. Unfollowing erases the posts of strangers
    /// received through it.
    pub fn suivre_point(&mut self, id: &IdPoint, oui: bool) -> Resultat<()> {
        if oui && self.point(id)?.is_none() {
            return Err(refus("point inconnu : scannez-le d'abord"));
        }
        let mut suivis = self.points_suivis()?;
        suivis.retain(|s| s != id);
        if oui {
            suivis.push(*id);
        }
        self.depot
            .definir_reglage(REGLAGE_SUIVIS, Some(&postcard::to_stdvec(&suivis)?))?;
        self.nettoyer_inconnus()?;
        Ok(())
    }

    /// Posts of a point's channel, newest first.
    pub fn posts_du_point(&self, id: &IdPoint) -> Resultat<Vec<Post>> {
        Ok(self
            .fil_complet(usize::MAX)?
            .into_iter()
            .filter(|p| p.contenu.audience.points.contains(id))
            .collect())
    }

    /// The followed point a post reached me through (its title), if any.
    pub(crate) fn point_du_post(&self, post: &Post) -> Resultat<Option<String>> {
        let suivis = self.points_suivis()?;
        for id in &post.contenu.audience.points {
            if suivis.contains(id) {
                if let Some(c) = self.point(id)? {
                    return Ok(Some(c.point().contenu.titre.clone()));
                }
            }
        }
        Ok(None)
    }

    fn posts_du_jour_dans(&self, id: &IdPoint, post: &Post) -> Resultat<usize> {
        let h = post.contenu.horodatage;
        let auteur = post.contenu.auteur;
        let ident = post.id();
        Ok(self
            .depot
            .posts(usize::MAX)?
            .iter()
            .filter(|p| {
                p.contenu.auteur == auteur
                    && p.contenu.audience.points.contains(id)
                    && p.contenu.horodatage <= h
                    && p.contenu.horodatage + JOUR_MS > h
                    && p.id() != ident
            })
            .count())
    }

    /// May this post (from a stranger) enter the channel of point `id`?
    /// The point's author always may (a shop window, the hall's initiator); in an open place,
    /// any sponsored author. Shop windows: at most `VITRINE_POSTS_JOUR` posts a day.
    pub(crate) fn admis_dans_point(&self, id: &IdPoint, post: &Post, parraine: bool) -> Resultat<bool> {
        let Some(connu) = self.point(id)? else {
            return Ok(false);
        };
        if !connu.vivant(maintenant_ms()) {
            return Ok(false);
        }
        let p = &connu.point().contenu;
        if post.contenu.auteur == p.auteur {
            if matches!(p.genre, GenrePoint::Vitrine { .. }) {
                return Ok(self.posts_du_jour_dans(id, post)? < VITRINE_POSTS_JOUR);
            }
            return Ok(true);
        }
        Ok(parraine && matches!(p.genre, GenrePoint::Lieu { ferme: false, .. }))
    }

    /// Before publishing in a point's channel: the point is live, I may post in it, and a
    /// shop window keeps to its daily posts.
    pub(crate) fn verifier_publication_point(&self, audience: &Audience) -> Resultat<()> {
        for id in &audience.points {
            let connu = self.point(id)?.ok_or_else(|| refus("point inconnu"))?;
            if !connu.vivant(maintenant_ms()) {
                return Err(refus("ce point est terminé"));
            }
            let p = &connu.point().contenu;
            if p.auteur == self.cle() {
                if matches!(p.genre, GenrePoint::Vitrine { .. }) {
                    let depuis = maintenant_ms().saturating_sub(JOUR_MS);
                    let du_jour = self
                        .mes_posts()?
                        .iter()
                        .filter(|q| q.contenu.audience.points.contains(id) && q.contenu.horodatage > depuis)
                        .count();
                    if du_jour >= VITRINE_POSTS_JOUR {
                        return Err(refus(format!(
                            "{VITRINE_POSTS_JOUR} nouvelles par jour au plus dans une vitrine"
                        )));
                    }
                }
            } else if !matches!(p.genre, GenrePoint::Lieu { ferme: false, .. }) {
                return Err(refus("seul l'auteur publie dans ce point"));
            }
        }
        Ok(())
    }

    /// `true` only the first time it is asked for `quoi` (one-time offers, such as reading the
    /// clipboard once after installing from a poster).
    pub fn premiere_fois(&mut self, quoi: &str) -> Resultat<bool> {
        let cle = format!("une_fois:{quoi}");
        if self.depot.reglage(&cle)?.is_some() {
            return Ok(false);
        }
        self.depot.definir_reglage(&cle, Some(&[1]))?;
        Ok(true)
    }

    /// Forgets points past their expiry (withdrawn ones are kept until then, so the
    /// withdrawal keeps travelling).
    pub(crate) fn purger_points(&mut self) -> Resultat<usize> {
        let maintenant = maintenant_ms();
        let mut retires = 0;
        let mut suivis = self.points_suivis()?;
        for connu in self.points_connus()? {
            if connu.point().expire(maintenant) {
                let id = connu.id();
                self.depot.definir_reglage(&cle_point(&id), None)?;
                suivis.retain(|s| *s != id);
                retires += 1;
            }
        }
        if retires > 0 {
            self.depot
                .definir_reglage(REGLAGE_SUIVIS, Some(&postcard::to_stdvec(&suivis)?))?;
        }
        Ok(retires)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horloge::regler_heure_simulee;
    use crate::points::{GenreLieu, QuoiRecherche};
    use crate::{Canal, Depot, Identite, Lien, StockageMemoire};

    const DEBUT: u64 = 1_803_884_400_000;

    fn compte_sur(depot: Box<dyn Depot>, nom: &str, points: i64) -> Compte {
        let mut c = Compte::creer(depot, nom, 46.52, 6.63).unwrap();
        c.regler_points_simulation(points).unwrap();
        c
    }

    fn compte(nom: &str, points: i64) -> Compte {
        compte_sur(Box::new(StockageMemoire::nouveau()), nom, points)
    }

    fn annonce(titre: &str) -> BrouillonPoint {
        BrouillonPoint::nouveau(
            titre,
            "À voir devant la maison.",
            GenrePoint::Annonce {
                prix_centimes: Some(2_000),
                don: false,
                pret: false,
            },
        )
    }

    fn lieu(titre: &str, lieu: GenreLieu) -> BrouillonPoint {
        BrouillonPoint::nouveau(titre, "", GenrePoint::Lieu { lieu, ferme: false })
    }

    fn vitrine() -> BrouillonPoint {
        BrouillonPoint::nouveau(
            "Boulangerie du Bourg",
            "Pain au levain, tresses le dimanche.",
            GenrePoint::Vitrine {
                horaires: Some("7:00-18:30, fermé le lundi".into()),
            },
        )
    }

    fn parrainer(filleul: &mut Compte) -> crate::Parrainage {
        let parrain = Identite::generer("Marraine", 46.52, 6.63).unwrap();
        let p = parrain
            .parrainer(&filleul.invitation_brute(None).unwrap(), &crate::rencontre::rencontre_entre(&parrain, filleul.identite()))
            .unwrap();
        filleul.recevoir_parrainage(&p).unwrap();
        p
    }

    #[test]
    fn paliers_et_quotas() {
        regler_heure_simulee(Some(DEBUT));
        let mut pousse = compte("Paul", 0);
        assert!(pousse.premiere_fois("presse_papier").unwrap());
        assert!(!pousse.premiere_fois("presse_papier").unwrap(), "a one-time offer is made once");
        // Sprout: listings and lost / found, not shop windows nor questions.
        assert!(pousse.creer_point(vitrine()).is_err());
        for i in 0..3 {
            pousse.creer_point(annonce(&format!("Objet {i}"))).unwrap();
        }
        let refus = pousse.creer_point(annonce("Objet 4")).unwrap_err().to_string();
        assert!(refus.contains("quota"), "{refus}");
        let chat = |n: &str| {
            BrouillonPoint::nouveau(
                n,
                "",
                GenrePoint::Recherche {
                    quoi: QuoiRecherche::Animal,
                    perdu: true,
                },
            )
        };
        // Three live points is the Sprout maximum, even for another kind.
        assert!(pousse
            .creer_point(chat("Chat perdu"))
            .unwrap_err()
            .to_string()
            .contains("en cours"));
        regler_heure_simulee(Some(DEBUT + 8 * JOUR_MS));
        pousse.purger().unwrap();
        pousse.creer_point(chat("Chat perdu")).unwrap();
        assert!(
            pousse.creer_point(chat("Autre chat")).is_err(),
            "one lost / found a week"
        );

        let mut tilleul = compte("Tina", 150);
        let q = BrouillonPoint::nouveau(
            "Un banc sous le tilleul ?",
            "Consultatif.",
            GenrePoint::Question {
                options: vec!["Oui".into(), "Non".into()],
                cloture: maintenant_ms() + 7 * JOUR_MS,
            },
        );
        assert!(pousse.creer_point(q.clone()).is_err());
        tilleul.creer_point(q.clone()).unwrap();
        assert!(tilleul.creer_point(q).is_err(), "one question a week at Linden");
        let droits = tilleul.droits_points().unwrap();
        let d = droits.iter().find(|d| d.genre == TypePoint::Annonce).unwrap();
        assert_eq!((d.quota, d.utilises), (8, 0));
        regler_heure_simulee(None);
    }

    #[test]
    fn une_institution_verifiee_ouvre_un_pilier_sans_palier() {
        let commune = Identite::depuis_octets(&[7u8; 32], "Commune de X".into(), "u0k8g".into());
        let mut c = Compte::avec_identite(Box::new(StockageMemoire::nouveau()), commune).unwrap();
        let mut pilier = lieu("Pilier public", GenreLieu::Pilier);
        pilier.domaine = Some("commune-x.ch".into());
        assert!(c.creer_point(pilier.clone()).is_err(), "not verified yet");
        c.declarer_institution("commune-x.ch", include_str!("../tests/fixtures/tilo.json"))
            .unwrap();
        c.creer_point(pilier).unwrap();
        // No extra reach elsewhere: a listing still follows the tier.
        assert!(c.creer_point(lieu("Sans domaine", GenreLieu::Autre)).is_err());
    }

    #[test]
    fn suivre_une_vitrine_comme_un_canal() {
        let mut boulangerie = compte("Boulangerie Dupont", 40);
        let mut lecteur = compte("Léa", 0);
        let partage = boulangerie.creer_point(vitrine()).unwrap();
        let id = partage.point.id();
        for i in 0..VITRINE_POSTS_JOUR {
            boulangerie
                .publier(&format!("Nouvelle fournée {i}"), None, false, Audience::point(id))
                .unwrap();
        }
        assert!(
            boulangerie
                .publier("Encore une", None, false, Audience::point(id))
                .is_err(),
            "three shop window posts a day"
        );
        // Scanning the sticker: the reader stores and follows the point.
        let code = partage.encoder().unwrap();
        let lu = PointPartage::decoder(&code).unwrap();
        assert!(lecteur.integrer_point(lu).unwrap());
        assert!(lecteur.suivre_point(&id, true).is_ok());
        let canal = Canal::Point(id);
        let bilan = lecteur
            .integrer_canal(&canal, boulangerie.cle(), boulangerie.publications(&canal).unwrap())
            .unwrap();
        assert_eq!(
            bilan.nouveaux, VITRINE_POSTS_JOUR,
            "the shop needs no sponsor in its own window"
        );
        let post = lecteur.posts_du_point(&id).unwrap().remove(0);
        assert_eq!(
            lecteur.confiance(&post).unwrap().lien,
            Lien::ViaPoint("Boulangerie du Bourg".into())
        );
        // A sponsored stranger cannot post in somebody's shop window.
        let mut intrus = compte("Intrus", 40);
        let parrainage = parrainer(&mut intrus);
        intrus.integrer_point(partage.clone()).unwrap();
        assert!(intrus.publier("Pub !", None, false, Audience::point(id)).is_err());
        let faux = Post::creer(
            intrus.identite(),
            99,
            crate::Brouillon {
                texte: "Pub !",
                media: None,
                relayable: false,
                audience: Audience::point(id),
                remplace: None,
                langue: None,
                genre: crate::Genre::Post,
            },
        )
        .unwrap();
        let bilan = lecteur
            .integrer_canal(
                &canal,
                intrus.cle(),
                vec![crate::PublicationSujet {
                    post: faux,
                    parrainages: vec![parrainage],
                    vitrine: false,
                    attestations: None,
                }],
            )
            .unwrap();
        assert_eq!((bilan.nouveaux, bilan.rejetes), (0, 1));
        // Unfollowing erases what came through the point.
        lecteur.suivre_point(&id, false).unwrap();
        assert!(lecteur.posts_du_point(&id).unwrap().is_empty());
    }

    #[test]
    fn boite_a_livres_ouverte_aux_parraines() {
        let mut initiatrice = compte("Iris", 40);
        let boite = initiatrice
            .creer_point(lieu("Boîte à livres du Bourg", GenreLieu::BoiteALivres))
            .unwrap();
        let id = boite.point.id();
        let canal = Canal::Point(id);
        let mut voisin = compte("Victor", 0);
        let mut anonyme = compte("Anonyme", 0);
        let mut lecteur = compte("Léa", 0);
        for c in [&mut voisin, &mut anonyme, &mut lecteur] {
            c.integrer_point(boite.clone()).unwrap();
            c.suivre_point(&id, true).unwrap();
        }
        let parrainage = parrainer(&mut voisin);
        voisin
            .publier("Trois polars déposés ce matin", None, false, Audience::point(id))
            .unwrap();
        anonyme.publier("Moi aussi", None, false, Audience::point(id)).unwrap();
        let mut pub_voisin = voisin.publications(&canal).unwrap();
        pub_voisin[0].parrainages = vec![parrainage];
        assert_eq!(
            lecteur
                .integrer_canal(&canal, voisin.cle(), pub_voisin)
                .unwrap()
                .nouveaux,
            1
        );
        let b = lecteur
            .integrer_canal(&canal, anonyme.cle(), anonyme.publications(&canal).unwrap())
            .unwrap();
        assert_eq!((b.nouveaux, b.rejetes), (0, 1), "unsponsored authors are refused");
    }

    #[test]
    fn revisions_renouvellement_et_retrait() {
        regler_heure_simulee(Some(DEBUT));
        let mut vendeur = compte("Victor", 0);
        let mut lecteur = compte("Léa", 0);
        let v0 = vendeur.creer_point(annonce("Vélo")).unwrap();
        let id = v0.point.id();
        assert!(lecteur.integrer_point(v0.clone()).unwrap());
        regler_heure_simulee(Some(DEBUT + JOUR_MS));
        let mut b = annonce("Vélo");
        b.texte = "Prix baissé !".into();
        let v1 = vendeur.reviser_point(&id, b).unwrap();
        assert_eq!(v1.point.contenu.revision, 1);
        assert_eq!(
            v1.point.contenu.expire_le, v0.point.contenu.expire_le,
            "an edit keeps the expiry"
        );
        assert!(lecteur.integrer_point(v1.clone()).unwrap());
        assert!(
            !lecteur.integrer_point(v0.clone()).unwrap(),
            "an older revision never wins"
        );
        assert_eq!(
            lecteur.point(&id).unwrap().unwrap().point().contenu.texte,
            "Prix baissé !"
        );
        // A revision may not change the kind.
        let mut autre = vitrine();
        autre.titre = "Vélo".into();
        assert!(vendeur.reviser_point(&id, autre).is_err());
        // Renewing gives a full week again and counts in the quota.
        regler_heure_simulee(Some(DEBUT + 6 * JOUR_MS));
        let avant = vendeur.droits_points().unwrap()[0].utilises;
        let v2 = vendeur.renouveler_point(&id).unwrap();
        assert_eq!(v2.point.contenu.expire_le, DEBUT + 13 * JOUR_MS);
        assert_eq!(vendeur.droits_points().unwrap()[0].utilises, avant + 1);
        lecteur.integrer_point(v2).unwrap();
        // Sold: the withdrawal ends it everywhere; nobody else can sign it.
        let faux = RetraitPoint::signer(lecteur.identite(), id, MotifRetrait::Vendu).unwrap();
        assert!(lecteur.integrer_retrait(faux).is_err());
        let retrait = vendeur.retirer_point(&id, MotifRetrait::Vendu).unwrap();
        let etat = vendeur.etat_point(&id).unwrap().unwrap();
        assert_eq!(etat.retrait, Some(retrait));
        assert!(lecteur.integrer_etat_point(etat).unwrap());
        assert!(!lecteur.point(&id).unwrap().unwrap().vivant(maintenant_ms()));
        assert_eq!(vendeur.points_actifs().unwrap(), 0);
        // Expired points are forgotten.
        regler_heure_simulee(Some(DEBUT + 14 * JOUR_MS));
        lecteur.purger().unwrap();
        assert!(lecteur.point(&id).unwrap().is_none());
        regler_heure_simulee(None);
    }

    #[test]
    fn plafond_cote_recepteur() {
        // A modified client may claim any tier: receivers cap what one author floods them with.
        let ferme = Identite::generer("Ferme à clés", 46.52, 6.63).unwrap();
        let mut lecteur = compte("Léa", 0);
        for n in 0..POINTS_RECUS_SEMAINE_MAX as u64 {
            let p = Point::signer(&ferme, n + 1, 0, None, annonce(&format!("Objet {n}"))).unwrap();
            assert!(lecteur.integrer_point(PointPartage::nouveau(p, &[])).unwrap());
        }
        let p = Point::signer(&ferme, 99, 0, None, annonce("Un de trop")).unwrap();
        assert!(lecteur.integrer_point(PointPartage::nouveau(p, &[])).is_err());
        // Hidden authors are ignored.
        let autre = Identite::generer("Masqué", 46.52, 6.63).unwrap();
        lecteur.masquer(&autre.cle_publique(), true).unwrap();
        let p = Point::signer(&autre, 1, 0, None, annonce("Rien")).unwrap();
        assert!(!lecteur.integrer_point(PointPartage::nouveau(p, &[])).unwrap());
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn points_dans_sqlite() {
        let depot = Box::new(crate::StockageSqlite::en_memoire().unwrap());
        let mut c = compte_sur(depot, "Sam", 40);
        let p = c.creer_point(vitrine()).unwrap();
        let id = p.point.id();
        c.publier("Ouvert dimanche", None, false, Audience::point(id)).unwrap();
        assert_eq!(c.mes_points().unwrap().len(), 1);
        assert_eq!(c.points_suivis().unwrap(), vec![id]);
        assert_eq!(c.posts_du_point(&id).unwrap().len(), 1);
        c.retirer_point(&id, MotifRetrait::Retire).unwrap();
        assert!(c.point(&id).unwrap().unwrap().retrait.is_some());
    }
}
