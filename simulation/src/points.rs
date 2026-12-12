//! Tilo points in the simulated world (`docs/design/points-tilo.md`): a sale, a lost cat,
//! a place question, a book box. A point is printed (a `pt1.…` code in an URL fragment) and
//! "scanned" by people standing in front of it; following it makes its channel travel like a
//! topic, and its revisions and withdrawal travel in the same room.
//!
//! Replies to a point (contact the seller, "I saw the cat", a vote on a place question) open
//! passage contacts (`noyau::passage`); their sealed envelopes travel through a contact the
//! two people share (normal sync, two hops) or through the neighbourhood's community mailbox
//! (`Monde::boite_quartier`, run by the community relay), which every point lists by default.

use noyau::points::{BrouillonPoint, FormatQr, GenrePoint, IdPoint, MotifRetrait, VISIONNEUSE};
use noyau::{Audience, CarteSignataire, Erreur, GenreRetour, LienSignataire, Recu, Resultat};

use crate::{GenreEvenement, Monde};

/// A point as one person sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct VuePoint {
    pub id: IdPoint,
    pub titre: String,
    pub texte: String,
    pub genre: GenrePoint,
    /// Name as signed.
    pub auteur: String,
    pub auteur_personne: Option<usize>,
    pub zone: String,
    pub signe_le: u64,
    pub expire_le: u64,
    /// Not expired and not withdrawn.
    pub vivant: bool,
    pub retrait: Option<MotifRetrait>,
    pub suivi: bool,
    pub de_moi: bool,
    /// Texts posted in the point's channel, newest first.
    pub nouvelles: Vec<String>,
}

/// URL of the neighbourhood's community mailbox in the simulated world.
pub const BOITE_QUARTIER: &str = "https://boite.tilo-quartier.ch";

/// A passage contact as one person sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct VuePassage {
    /// The other person, if they are in the simulated world.
    pub personne: Option<usize>,
    /// Their name as signed (unverified).
    pub nom: String,
    pub point: IdPoint,
    pub titre_point: String,
    pub mon_point: bool,
    pub expire_le: u64,
    pub connu_via: Option<String>,
    /// Oldest first: (from me, text).
    pub messages: Vec<(bool, String)>,
    pub restants: usize,
}

/// A point printed by someone, visible in the street (not scanned yet).
#[derive(Clone, Debug, PartialEq)]
pub struct Affiche {
    pub auteur: usize,
    pub id: IdPoint,
    pub titre: String,
    pub genre: GenrePoint,
}

fn motif_texte(m: MotifRetrait) -> &'static str {
    match m {
        MotifRetrait::Vendu => "vendu",
        MotifRetrait::Trouve => "retrouvé",
        MotifRetrait::Retire => "retiré",
    }
}

/// How the signer card describes the signer (French; the demo translates).
pub fn lien_texte(carte: &CarteSignataire) -> String {
    match &carte.lien {
        LienSignataire::Moi => "Vous".into(),
        LienSignataire::Contact => "Contact".into(),
        LienSignataire::VerifieVia(d) => format!("Vérifié via {d}"),
        LienSignataire::ConnuVia(n) => format!("Connu·e via {n}"),
        LienSignataire::ParraineParConnu(n) => format!("Parrainé·e par {n}"),
        LienSignataire::Inconnu => "Inconnu·e".into(),
    }
}

impl Monde {
    /// Title of a point as `personne` knows it (or a short id).
    pub fn titre_point(&self, personne: usize, id: &IdPoint) -> String {
        self.compte(personne)
            .point(id)
            .ok()
            .flatten()
            .map(|c| c.point().contenu.titre.clone())
            .unwrap_or_else(|| id.hex()[..8].to_string())
    }

    /// `personne` creates and prints a point (gated by their tier and quotas).
    pub fn creer_point(&mut self, personne: usize, mut brouillon: BrouillonPoint) -> Resultat<IdPoint> {
        self.verifier_actif(personne)?;
        // Every point lists the neighbourhood's mailbox, so strangers can answer it.
        if brouillon.boites.is_empty() {
            brouillon.boites = vec![BOITE_QUARTIER.to_string()];
        }
        let titre = brouillon.titre.clone();
        let partage = self.compte_mut(personne).creer_point(brouillon)?;
        let taille = partage.encoder()?.len();
        let texte = format!(
            "{} imprime un point Tilo « {titre} » ({taille} caractères dans le QR, aucune adresse personnelle).",
            self.personnes[personne].prenom
        );
        self.noter(GenreEvenement::Publication, texte);
        Ok(partage.point.id())
    }

    /// The URL printed on one of my points, for a print format.
    pub fn url_point(&self, personne: usize, id: &IdPoint, format: FormatQr) -> Resultat<String> {
        let compte = self.compte(personne);
        let partage = compte.partage_point(id)?;
        let (code, _) = noyau::points::encoder_pour(&partage.point, &partage.parrainages, format)?;
        Ok(format!("{VISIONNEUSE}#{code}"))
    }

    /// `personne` stands in front of a point and scans it: returns the signer card.
    pub fn scanner_point(&mut self, personne: usize, code: &str) -> Resultat<CarteSignataire> {
        self.verifier_actif(personne)?;
        let (partage, carte) = self.compte_mut(personne).scanner_point(code)?;
        let mut texte = format!(
            "{} scanne « {} » signé par {} ({}, {}).",
            self.personnes[personne].prenom,
            partage.point.contenu.titre,
            carte.nom,
            lien_texte(&carte),
            carte.mots(noyau::Langue::Francais).join(" · ")
        );
        if carte.alerte_autocollant.is_some() {
            texte.push_str(" Attention : ce lieu était signé par quelqu'un d'autre !");
        } else if carte.compte_recent {
            texte.push_str(" Compte récent.");
        }
        self.noter(GenreEvenement::Reception, texte);
        Ok(carte)
    }

    /// Scans the point `id` as printed by its author (shortcut for the demo and the tests).
    pub fn scanner_point_de(&mut self, personne: usize, auteur: usize, id: &IdPoint) -> Resultat<CarteSignataire> {
        let url = self.url_point(auteur, id, FormatQr::Affiche)?;
        self.scanner_point(personne, &url)
    }

    pub fn suivre_point(&mut self, personne: usize, id: &IdPoint, oui: bool) -> Resultat<()> {
        self.verifier_actif(personne)?;
        self.compte_mut(personne).suivre_point(id, oui)?;
        if oui {
            let texte = format!(
                "{} suit le point « {} » : ses nouvelles arriveront dans son fil.",
                self.personnes[personne].prenom,
                self.titre_point(personne, id)
            );
            self.noter(GenreEvenement::Sujet, texte);
        }
        Ok(())
    }

    /// Posts a short update in a point's channel.
    pub fn publier_dans_point(&mut self, personne: usize, id: &IdPoint, texte: &str) -> Resultat<()> {
        self.verifier_actif(personne)?;
        self.compte_mut(personne)
            .publier(texte, None, false, Audience::point(*id))?;
        let t = format!(
            "{} publie dans le point « {} ».",
            self.personnes[personne].prenom,
            self.titre_point(personne, id)
        );
        self.noter(GenreEvenement::Publication, t);
        Ok(())
    }

    /// Ends one of my points (sold, found, withdrawn).
    pub fn retirer_point(&mut self, personne: usize, id: &IdPoint, motif: MotifRetrait) -> Resultat<()> {
        self.verifier_actif(personne)?;
        let titre = self.titre_point(personne, id);
        self.compte_mut(personne).retirer_point(id, motif)?;
        let texte = format!(
            "{} marque « {titre} » comme {} : le point s'éteint chez tous ceux qui le suivent.",
            self.personnes[personne].prenom,
            motif_texte(motif)
        );
        self.noter(GenreEvenement::Publication, texte);
        Ok(())
    }

    /// The points `personne` knows, newest first.
    pub fn points(&self, personne: usize) -> Vec<VuePoint> {
        let compte = self.compte(personne);
        let suivis = compte.points_suivis().unwrap_or_default();
        let maintenant = noyau::maintenant_ms();
        compte
            .points_connus()
            .unwrap_or_default()
            .into_iter()
            .map(|c| {
                let p = c.point().contenu.clone();
                let id = c.id();
                VuePoint {
                    id,
                    titre: p.titre,
                    texte: p.texte,
                    genre: p.genre,
                    auteur: p.nom_auteur,
                    auteur_personne: self.personne_de_cle(&p.auteur),
                    zone: p.zone,
                    signe_le: p.horodatage,
                    expire_le: p.expire_le,
                    vivant: c.vivant(maintenant),
                    retrait: c.retrait.as_ref().map(|r| r.contenu.motif),
                    suivi: suivis.contains(&id),
                    de_moi: p.auteur == compte.cle(),
                    nouvelles: compte
                        .posts_du_point(&id)
                        .unwrap_or_default()
                        .iter()
                        .map(|q| q.contenu.texte.clone())
                        .collect(),
                }
            })
            .collect()
    }

    /// Posters and stickers in the street around `personne` (within 15 km): live points of
    /// other people that this person has not scanned yet. This is the demo's "camera".
    pub fn affiches_autour(&self, personne: usize) -> Vec<Affiche> {
        let ma_zone = self.zone(personne);
        let connus: Vec<IdPoint> = self
            .compte(personne)
            .points_connus()
            .unwrap_or_default()
            .iter()
            .map(|c| c.id())
            .collect();
        let maintenant = noyau::maintenant_ms();
        let mut liste = Vec::new();
        for auteur in 0..self.personnes.len() {
            if auteur == personne || self.personnes[auteur].debranchee {
                continue;
            }
            for c in self.compte(auteur).mes_points().unwrap_or_default() {
                let p = &c.point().contenu;
                let proche = noyau::geohash::distance_km(&p.zone, &ma_zone).is_some_and(|d| d <= 15.0);
                if c.vivant(maintenant) && proche && !connus.contains(&c.id()) {
                    liste.push(Affiche {
                        auteur,
                        id: c.id(),
                        titre: p.titre.clone(),
                        genre: p.genre.clone(),
                    });
                }
            }
        }
        liste
    }

    pub fn point_de(&self, personne: usize, id: &IdPoint) -> Resultat<VuePoint> {
        self.points(personne)
            .into_iter()
            .find(|v| v.id == *id)
            .ok_or_else(|| Erreur::Refus("point inconnu".into()))
    }

    /// Point rooms: followers receive the newest revision and the withdrawal from the author's
    /// device (or its node). Real app: one iroh-gossip room per point (later).
    pub(crate) fn synchro_points(&mut self) {
        for lecteur in 0..self.personnes.len() {
            let tel = self.telephone(lecteur);
            if !self.appareils[tel].en_ligne || self.personnes[lecteur].debranchee {
                continue;
            }
            for id in self.compte(lecteur).points_suivis().unwrap_or_default() {
                let Some(auteur) = self
                    .compte(lecteur)
                    .point(&id)
                    .ok()
                    .flatten()
                    .and_then(|c| self.personne_de_cle(&c.point().contenu.auteur))
                else {
                    continue;
                };
                if auteur == lecteur {
                    continue;
                }
                let Some(serveur) = self.serveur_pour(auteur) else {
                    continue;
                };
                let Some(etat) = self.appareils[serveur]
                    .compte
                    .as_ref()
                    .and_then(|c| c.etat_point(&id).ok().flatten())
                else {
                    continue;
                };
                let retrait = etat.retrait.as_ref().map(|r| r.contenu.motif);
                if self.compte_mut(lecteur).integrer_etat_point(etat).unwrap_or(false) {
                    let titre = self.titre_point(lecteur, &id);
                    let texte = match retrait {
                        Some(m) => format!(
                            "{} apprend que « {titre} » est {}.",
                            self.personnes[lecteur].prenom,
                            motif_texte(m)
                        ),
                        None => format!(
                            "{} reçoit une nouvelle version de « {titre} ».",
                            self.personnes[lecteur].prenom
                        ),
                    };
                    self.noter(GenreEvenement::Sujet, texte);
                }
            }
        }
    }
}

impl Monde {
    fn texte_retour(genre: &GenreRetour) -> String {
        match genre {
            GenreRetour::Vote { choix } => format!("(vote : option {})", choix + 1),
            GenreRetour::Vu { texte, .. } => format!("Vu ! {texte}"),
            other => other.texte().unwrap_or_default().to_string(),
        }
    }

    /// `personne` contacts the author of a point they scanned (passage contact).
    pub fn contacter_point(&mut self, personne: usize, id: &IdPoint, texte: &str) -> Resultat<()> {
        self.verifier_actif(personne)?;
        self.compte_mut(personne).contacter_point(id, texte)?;
        let t = format!(
            "{} écrit à l'auteur de « {} » : enveloppe scellée, seul l'auteur peut l'ouvrir. Contact de passage, 30 jours.",
            self.personnes[personne].prenom,
            self.titre_point(personne, id)
        );
        self.noter(GenreEvenement::Message, t);
        Ok(())
    }

    /// "I saw it" on a lost/found point.
    pub fn signaler_vu(&mut self, personne: usize, id: &IdPoint, texte: &str) -> Resultat<()> {
        self.verifier_actif(personne)?;
        let zone = self.zone(personne);
        self.compte_mut(personne).signaler_vu(id, texte, Some(zone))?;
        let t = format!(
            "{} signale « vu ! » sur « {} ».",
            self.personnes[personne].prenom,
            self.titre_point(personne, id)
        );
        self.noter(GenreEvenement::Message, t);
        Ok(())
    }

    /// A vote on a place question, from the poster.
    pub fn voter_point(&mut self, personne: usize, id: &IdPoint, choix: u8) -> Resultat<()> {
        self.verifier_actif(personne)?;
        self.compte_mut(personne).voter_point(id, choix)?;
        let t = format!(
            "{} vote sur « {} » (consultatif, signé, visible de l'auteur).",
            self.personnes[personne].prenom,
            self.titre_point(personne, id)
        );
        self.noter(GenreEvenement::Publication, t);
        Ok(())
    }

    /// A message to a passage contact (both sides).
    pub fn ecrire_passage(&mut self, personne: usize, a: usize, texte: &str) -> Resultat<()> {
        self.verifier_actif(personne)?;
        let cle = self.compte(a).cle();
        self.compte_mut(personne).ecrire_passage(&cle, texte)?;
        let t = format!(
            "{} répond à {} (contact de passage).",
            self.personnes[personne].prenom, self.personnes[a].prenom
        );
        self.noter(GenreEvenement::Message, t);
        Ok(())
    }

    /// Ends a passage contact (and hides the key).
    pub fn terminer_passage(&mut self, personne: usize, a: usize) -> Resultat<()> {
        let cle = self.compte(a).cle();
        self.compte_mut(personne).terminer_passage(&cle)
    }

    /// The live passage contacts of `personne`.
    pub fn passages(&self, personne: usize) -> Vec<VuePassage> {
        let compte = self.compte(personne);
        compte
            .passages()
            .unwrap_or_default()
            .into_iter()
            .map(|p| VuePassage {
                personne: self.personne_de_cle(&p.cle),
                nom: p.nom,
                point: p.point,
                titre_point: p.titre_point,
                mon_point: p.mon_point,
                expire_le: p.expire_le,
                connu_via: p.connu_via,
                messages: compte
                    .conversation_passage(&p.cle)
                    .unwrap_or_default()
                    .iter()
                    .map(|m| (m.de_moi, Self::texte_retour(&m.genre)))
                    .collect(),
                restants: compte.messages_passage_restants(&p.cle).unwrap_or(0),
            })
            .collect()
    }

    /// Votes on one of my place questions (author only).
    pub fn votes_point(&self, personne: usize, id: &IdPoint) -> Option<noyau::VotesPoint> {
        self.compte(personne).votes_point(id).ok().flatten()
    }

    /// The neighbourhood mailbox (on the community relay, when it is online): everyone
    /// publishes the points that list it, deposits their envelopes, collects their own.
    pub(crate) fn synchro_boite(&mut self) {
        if !self.appareils[crate::qui::RELAIS].en_ligne {
            return;
        }
        let maintenant = noyau::maintenant_ms();
        let visiteurs: Vec<usize> = (0..self.personnes.len())
            .filter(|&p| {
                self.appareils[self.telephone(p)].en_ligne
                    && !self.personnes[p].debranchee
                    && self
                        .compte(p)
                        .boites_a_visiter()
                        .unwrap_or_default()
                        .iter()
                        .any(|b| b == BOITE_QUARTIER)
            })
            .collect();
        // First everyone hands in, then everyone collects (a round is "at the same time").
        for &personne in &visiteurs {
            let compte = self.compte(personne);
            let etats = compte.points_pour_boite(BOITE_QUARTIER).unwrap_or_default();
            let enveloppes = compte.enveloppes_pour_boite(BOITE_QUARTIER).unwrap_or_default();
            let _ = self.boite_quartier.publier(etats, maintenant);
            let _ = self.boite_quartier.deposer(enveloppes, maintenant);
        }
        for personne in visiteurs {
            let Ok(releve) = self.compte(personne).releve(BOITE_QUARTIER) else { continue };
            let recues = self.boite_quartier.relever(&releve, maintenant).unwrap_or_default();
            let recus = self.compte_mut(personne).recevoir_enveloppes(recues, None).unwrap_or_default();
            for r in recus {
                let texte = match r {
                    Recu::Passage(cle) => {
                        let nom = self
                            .compte(personne)
                            .passage(&cle)
                            .ok()
                            .flatten()
                            .map(|p| p.nom)
                            .unwrap_or_default();
                        format!(
                            "{} relève la boîte aux lettres du quartier : un message de {nom} (inconnu·e, contact de passage).",
                            self.personnes[personne].prenom
                        )
                    }
                    Recu::Vote(id) => format!(
                        "{} relève un vote sur « {} » dans la boîte du quartier.",
                        self.personnes[personne].prenom,
                        self.titre_point(personne, &id)
                    ),
                };
                self.noter(GenreEvenement::Message, texte);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use noyau::points::{GenreLieu, QuoiRecherche};
    use noyau::{maintenant_ms, LienSignataire, TypePoint};

    use super::*;
    use crate::qui::*;
    use crate::JOUR;

    fn annonce(titre: &str, texte: &str) -> BrouillonPoint {
        BrouillonPoint::nouveau(
            titre,
            texte,
            GenrePoint::Annonce {
                prix_centimes: Some(8_000),
                don: false,
                pret: false,
            },
        )
    }

    /// A bike for sale: a stranger scans the sticker, sees who signed it, follows it, and learns
    /// it is sold without being anybody's contact.
    #[test]
    fn un_velo_a_vendre() {
        let mut m = Monde::nouveau();
        m.rencontrer(ALICE, CAROLE).unwrap();
        m.parrainer(ALICE, CAROLE).unwrap();
        m.rencontrer(ALICE, GAELLE).unwrap();
        let velo = m
            .creer_point(CAROLE, annonce("Vélo de ville", "3 vitesses, pneus neufs, 80 francs."))
            .unwrap();
        let url = m.url_point(CAROLE, &velo, FormatQr::Affiche).unwrap();
        assert!(url.contains("#pt1."));
        assert!(!url.contains("inv1"));
        let carte = m.scanner_point(GAELLE, &url).unwrap();
        assert_eq!(carte.nom, m.compte(CAROLE).identite().nom);
        assert_eq!(
            carte.lien,
            LienSignataire::ParraineParConnu(m.compte(ALICE).identite().nom.clone())
        );
        assert!(carte.compte_recent, "first time Gaëlle sees Carole's key");
        m.suivre_point(GAELLE, &velo, true).unwrap();
        m.tour_de_synchro();
        assert!(m.point_de(GAELLE, &velo).unwrap().vivant);
        m.retirer_point(CAROLE, &velo, MotifRetrait::Vendu).unwrap();
        m.tour_de_synchro();
        let vu = m.point_de(GAELLE, &velo).unwrap();
        assert_eq!(vu.retrait, Some(MotifRetrait::Vendu));
        assert!(!m.est_contact(GAELLE, CAROLE), "no contact was created");
    }

    /// A lost cat: neighbours scan the poster, follow it, get the owner's updates, and the poster
    /// goes out when the cat is found.
    #[test]
    fn un_chat_perdu() {
        let mut m = Monde::nouveau();
        let chat = m
            .creer_point(
                EMMA,
                BrouillonPoint::nouveau(
                    "Chat perdu : Filou",
                    "Tigré, collier rouge, peureux. Vu près de la fontaine.",
                    GenrePoint::Recherche {
                        quoi: QuoiRecherche::Animal,
                        perdu: true,
                    },
                ),
            )
            .unwrap();
        for voisin in [DAVID, FARID] {
            m.scanner_point_de(voisin, EMMA, &chat).unwrap();
            m.suivre_point(voisin, &chat, true).unwrap();
        }
        m.publier_dans_point(EMMA, &chat, "Aperçu ce matin derrière la boulangerie !")
            .unwrap();
        m.tour_de_synchro();
        for voisin in [DAVID, FARID] {
            assert_eq!(
                m.point_de(voisin, &chat).unwrap().nouvelles,
                vec!["Aperçu ce matin derrière la boulangerie !".to_string()]
            );
        }
        // A second lost-cat poster the same week is refused (1 a week).
        assert!(m
            .creer_point(
                EMMA,
                BrouillonPoint::nouveau(
                    "Autre chat",
                    "",
                    GenrePoint::Recherche {
                        quoi: QuoiRecherche::Animal,
                        perdu: true
                    }
                )
            )
            .is_err());
        m.retirer_point(EMMA, &chat, MotifRetrait::Trouve).unwrap();
        m.tour_de_synchro();
        assert_eq!(m.point_de(DAVID, &chat).unwrap().retrait, Some(MotifRetrait::Trouve));
        // Two weeks later the poster is gone from every phone.
        m.avancer(15 * JOUR);
        m.tour_de_synchro();
        assert!(m.point_de(DAVID, &chat).is_err());
    }

    /// A consultative question under the linden: only from the Linden tier; scanning it shows
    /// the question and its closing date. (Ballots from strangers come with replies, step 5.)
    #[test]
    fn une_question_sous_le_tilleul() {
        let mut m = Monde::nouveau();
        let question = BrouillonPoint::nouveau(
            "Un banc sous le tilleul ?",
            "Question consultative du quartier.",
            GenrePoint::Question {
                options: vec!["Oui".into(), "Non".into(), "Plutôt une fontaine".into()],
                cloture: maintenant_ms() + 7 * JOUR,
            },
        );
        assert!(m.creer_point(HUGO, question.clone()).is_err(), "Sprout cannot ask");
        m.compte_mut(ALICE).regler_points_simulation(150).unwrap();
        let id = m.creer_point(ALICE, question).unwrap();
        let carte = m.scanner_point_de(BOB, ALICE, &id).unwrap();
        assert_eq!(carte.type_point, TypePoint::Question);
        let vu = m.point_de(BOB, &id).unwrap();
        assert!(matches!(vu.genre, GenrePoint::Question { ref options, .. } if options.len() == 3));
    }

    /// A book box: an open place; sponsored neighbours post what they leave in it, everyone who
    /// follows the box receives it.
    #[test]
    fn une_boite_a_livres() {
        let mut m = Monde::nouveau();
        m.compte_mut(ALICE).regler_points_simulation(40).unwrap();
        let boite = m
            .creer_point(
                ALICE,
                BrouillonPoint::nouveau(
                    "Boîte à livres du Bourg",
                    "Prenez, déposez.",
                    GenrePoint::Lieu {
                        lieu: GenreLieu::BoiteALivres,
                        ferme: false,
                    },
                ),
            )
            .unwrap();
        // Bob is sponsored (by Emma, whom he met), Hugo is not.
        m.rencontrer(EMMA, BOB).unwrap();
        m.parrainer(EMMA, BOB).unwrap();
        for p in [BOB, HUGO, DAVID] {
            m.scanner_point_de(p, ALICE, &boite).unwrap();
            m.suivre_point(p, &boite, true).unwrap();
        }
        m.publier_dans_point(BOB, &boite, "Trois polars déposés ce matin.")
            .unwrap();
        m.publier_dans_point(HUGO, &boite, "Un livre de cuisine.").unwrap();
        m.tour_de_synchro();
        let nouvelles = m.point_de(DAVID, &boite).unwrap().nouvelles;
        assert!(nouvelles.contains(&"Trois polars déposés ce matin.".to_string()));
        assert!(
            !nouvelles.contains(&"Un livre de cuisine.".to_string()),
            "unsponsored authors stay out"
        );
        assert!(
            m.creer_point(
                HUGO,
                BrouillonPoint::nouveau(
                    "Boîte",
                    "",
                    GenrePoint::Lieu {
                        lieu: GenreLieu::BoiteALivres,
                        ferme: false
                    }
                )
            )
            .is_err(),
            "places need the Young linden tier"
        );
    }

    /// A fake sticker glued over a shop's window: the scanner is warned.
    #[test]
    fn un_faux_autocollant() {
        let mut m = Monde::nouveau();
        m.compte_mut(FARID).regler_points_simulation(40).unwrap();
        m.compte_mut(GAELLE).regler_points_simulation(40).unwrap();
        let zone = m.zone(FARID);
        let vitrine = |n: &str| {
            let mut b = BrouillonPoint::nouveau(n, "", GenrePoint::Vitrine { horaires: None });
            b.zone = Some(zone.clone());
            b
        };
        let vrai = m.creer_point(FARID, vitrine("Épicerie du Bourg")).unwrap();
        let faux = m.creer_point(GAELLE, vitrine("Épicerie du Bourg")).unwrap();
        assert!(m
            .scanner_point_de(HUGO, FARID, &vrai)
            .unwrap()
            .alerte_autocollant
            .is_none());
        let carte = m.scanner_point_de(HUGO, GAELLE, &faux).unwrap();
        assert!(carte.alerte_autocollant.is_some());
    }

    /// Contact the seller: Gaëlle and Carole share no contact; the mailbox carries both ways,
    /// sealed. Then they meet at the sale and the passage contact becomes a real contact.
    #[test]
    fn contacter_la_vendeuse_par_la_boite() {
        let mut m = Monde::nouveau();
        let velo = m
            .creer_point(CAROLE, annonce("Vélo de ville", "3 vitesses, 80 francs."))
            .unwrap();
        m.scanner_point_de(GAELLE, CAROLE, &velo).unwrap();
        m.contacter_point(GAELLE, &velo, "Il est encore là ? Je peux passer samedi.")
            .unwrap();
        m.tour_de_synchro();
        let chez_carole = m.passages(CAROLE);
        assert_eq!(chez_carole.len(), 1);
        assert_eq!(chez_carole[0].personne, Some(GAELLE));
        assert!(chez_carole[0].mon_point);
        assert!(!m.est_contact(CAROLE, GAELLE));
        m.ecrire_passage(CAROLE, GAELLE, "Oui, samedi 10 h devant la poste.").unwrap();
        m.tour_de_synchro();
        let chez_gaelle = m.passages(GAELLE);
        assert_eq!(chez_gaelle[0].messages.len(), 2);
        assert!(!chez_gaelle[0].messages[1].0);
        // They meet at the sale: a real contact, the passage record is gone on both sides.
        m.rencontrer(CAROLE, GAELLE).unwrap();
        m.tour_de_synchro();
        assert!(m.passages(CAROLE).is_empty());
        assert!(m.passages(GAELLE).is_empty());
        assert!(m.est_contact(CAROLE, GAELLE));
    }

    /// "I saw the cat" travels without the mailbox through a shared contact (two hops), and
    /// the owner sees who carried it.
    #[test]
    fn vu_le_chat_par_un_contact_commun() {
        let mut m = Monde::nouveau();
        let chat = m
            .creer_point(
                EMMA,
                BrouillonPoint::nouveau(
                    "Chat perdu : Filou",
                    "Tigré, collier rouge.",
                    GenrePoint::Recherche {
                        quoi: QuoiRecherche::Animal,
                        perdu: true,
                    },
                ),
            )
            .unwrap();
        // The community relay is down: only the two-hop path works.
        m.appareils[crate::qui::RELAIS].en_ligne = false;
        m.rencontrer(HUGO, FARID).unwrap();
        m.rencontrer(FARID, EMMA).unwrap();
        assert!(!m.est_contact(HUGO, EMMA));
        m.scanner_point_de(HUGO, EMMA, &chat).unwrap();
        m.signaler_vu(HUGO, &chat, "Il dort sous ma voiture, rue du Lac.").unwrap();
        m.tour_de_synchro();
        m.tour_de_synchro();
        let chez_emma = m.passages(EMMA);
        assert_eq!(chez_emma.len(), 1);
        assert_eq!(chez_emma[0].personne, Some(HUGO));
        assert_eq!(chez_emma[0].connu_via.as_deref(), Some(m.compte(FARID).identite().nom.as_str()));
        assert!(chez_emma[0].messages[0].1.starts_with("Vu !"));
    }

    /// A place question answered from the poster; a key farm shows as a crowd of strangers.
    #[test]
    fn voter_sur_la_question_du_tilleul() {
        let mut m = Monde::nouveau();
        m.compte_mut(ALICE).regler_points_simulation(150).unwrap();
        let id = m
            .creer_point(
                ALICE,
                BrouillonPoint::nouveau(
                    "Un banc sous le tilleul ?",
                    "Question consultative.",
                    GenrePoint::Question {
                        options: vec!["Oui".into(), "Non".into()],
                        cloture: maintenant_ms() + 7 * JOUR,
                    },
                ),
            )
            .unwrap();
        if !m.est_contact(ALICE, BOB) {
            m.rencontrer(ALICE, BOB).unwrap();
        }
        for (p, choix) in [(BOB, 0), (DAVID, 0), (HUGO, 1)] {
            m.scanner_point_de(p, ALICE, &id).unwrap();
            m.voter_point(p, &id, choix).unwrap();
        }
        assert!(m.voter_point(BOB, &id, 1).is_err(), "once");
        m.tour_de_synchro();
        let v = m.votes_point(ALICE, &id).unwrap();
        assert_eq!(v.voix, vec![2, 1]);
        assert_eq!(v.votants, 3);
        assert!(v.votants_connus >= 1, "Bob is Alice's contact");
        assert!(v.votants_connus < v.votants);
    }
}
