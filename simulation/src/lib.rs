//! Network simulation using the real core (`noyau`): same signatures, same rules,
//! same sync protocol. Only the network and time are virtual.
//!
//! Eight people from Morges to Yverdon, their phones, Alice's personal node and a
//! community relay. On each turn, every online phone asks for the news from
//! its contacts, then from the topics it follows.
//!
//! Moderation: the real core jury (`noyau::greffe`): a report hides the post for the
//! reporter, a jury drawn around the author receives the case by sealed mail over the normal
//! sync, and the decision travels back the same way.

mod assemblee;
mod avance;
mod jury;
mod ordinateur;
mod plus;
mod points;
pub use points::{lien_texte, Affiche, VuePoint};
pub mod scenario;

pub use jury::{VueDecision, VueDossier, VueSignalement};
pub use ordinateur::{Navigateur, ORDINATEUR};
pub use plus::*;

/// Feed filter: what is published "à la ronde" (radius-limited) near me.
pub const FILTRE_AUTOUR: &str = "@autour";

use std::collections::BTreeSet;

use noyau::limites::{PERSISTANCE_DEPART_MS, RELAIS_MAX};
use noyau::synchro::{self, Hebergement, Source};
use noyau::{
    geohash, media, regler_heure_simulee, Audience, Canal, Compte, Erreur, Groupe, Lien, Liste, Media, Post, Resultat,
    Statut, StockageMemoire,
};

/// Monday 1 March 2027, 8:00 (Zurich time), in Unix milliseconds.
pub const DEBUT: u64 = 1_803_884_400_000;
pub const MINUTE: u64 = 60_000;
pub const HEURE: u64 = 60 * MINUTE;
pub const JOUR: u64 = 24 * HEURE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeAppareil {
    Telephone,
    NoeudPerso,
    Relais,
    /// A browser on a computer, linked to someone's phone.
    Ordinateur,
}

pub struct Appareil {
    pub nom: String,
    pub type_appareil: TypeAppareil,
    pub proprietaire: Option<usize>,
    pub en_ligne: bool,
    pub compte: Option<Compte>,
    pub hebergements: Vec<Hebergement>,
    pub hors_service: bool,
}

fn contexte(appareil: usize) -> Vec<u8> {
    format!("appareil-{appareil}").into_bytes()
}

pub struct Personne {
    pub nom: String,
    pub prenom: String,
    pub feminin: bool,
    pub ville: String,
    pub appareils: Vec<usize>,
    pub debranchee: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenreTransfert {
    Posts,
    Retraits,
    Interne,
    Hebergement,
    Sujet,
    Message,
    /// Commands from the linked computer to the phone.
    Pilotage,
    Refus,
}

#[derive(Clone, Debug)]
pub struct Transfert {
    pub de: usize,
    pub vers: usize,
    pub genre: GenreTransfert,
    pub nombre: usize,
    pub tour: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenreEvenement {
    Rencontre,
    Publication,
    Reception,
    Appareil,
    Expiration,
    Protection,
    Moderation,
    Sujet,
    Message,
    Information,
}

#[derive(Clone, Debug)]
pub struct Evenement {
    pub heure: u64,
    pub genre: GenreEvenement,
    pub texte: String,
}

/// What the interface shows for a post.
#[derive(Clone, Debug, PartialEq)]
pub struct VuePost {
    pub id: String,
    pub id_origine: String,
    pub auteur: String,
    pub auteur_personne: Option<usize>,
    pub texte: String,
    pub media: Option<VueMedia>,
    pub relayable: bool,
    pub audience: String,
    pub sujets: Vec<String>,
    pub hashtags: Vec<String>,
    pub horodatage: u64,
    pub chaine: Vec<String>,
    pub commentaire: Option<String>,
    pub confiance: String,
    pub lien_direct: bool,
    pub via_sujet: bool,
    pub de_moi: bool,
    pub modifie: bool,
    pub en_vitrine: bool,
    /// For my posts: "Suspended by you", "Under review by your sponsors"…
    pub etat: Option<String>,
    pub suspendu: bool,
    pub en_moderation: bool,
    pub peut_relayer: bool,
    pub raison_pas_relais: Option<String>,
    /// A jury judged it acceptable.
    pub juge_acceptable: bool,
    pub expire_dans: Option<u64>,
    pub poids: usize,
    /// Language announced by the author (of the original, for a relay).
    pub langue: Option<noyau::Langue>,
    pub genre: VueGenre,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueMedia {
    pub est_gif: bool,
    pub largeur: u32,
    pub hauteur: u32,
    pub octets: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueContact {
    pub nom: String,
    pub personne: Option<usize>,
    pub ville: String,
    pub distance_km: Option<f64>,
    pub parrains: Vec<String>,
    pub groupe: Option<Groupe>,
    pub niveau: u8,
    /// Met in person, with a meeting signed by both.
    pub en_vrai: bool,
    /// Marked "met" before 0.7, to confirm with a signed meeting.
    pub a_confirmer: bool,
    /// I signed my half (two scans, no network) and wait for their countersignature.
    pub en_attente: bool,
    /// Date of the signed meeting.
    pub rencontre_le: Option<u64>,
    pub en_pause: bool,
    pub masque: bool,
    pub restreint: bool,
    /// My private hashtags on them (Pro and Acquaintances only).
    pub etiquettes: Vec<String>,
    pub etiquetable: bool,
    /// When they were added (simulated milliseconds), if known.
    pub ajoute_le: Option<u64>,
    /// Added during the last 30 days.
    pub recent: bool,
    /// Never filed by hand yet.
    pub a_classer: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Publication {
    pub poids_fichier: Option<usize>,
    pub poids_post: usize,
    pub media: Option<VueMedia>,
}

pub struct Monde {
    pub heure: u64,
    pub tour: u64,
    pub personnes: Vec<Personne>,
    pub appareils: Vec<Appareil>,
    pub transferts: Vec<Transfert>,
    pub journal: Vec<Evenement>,
    /// Jury decisions already announced in the journal.
    pub decisions_annoncees: BTreeSet<[u8; 32]>,
    /// Pending online contact proposals: (from, to).
    pub propositions: Vec<(usize, usize)>,
    /// Sample photo already slimmed down (provided by the web demo): (original size, media).
    pub photo_exemple: Option<(usize, Media)>,
    /// Each person's latest encrypted backup (their "USB stick"), with the time.
    pub sauvegardes: Vec<Option<(Vec<u8>, u64)>>,
    /// The computer's browser (a single page open in the demo).
    pub navigateur: Navigateur,
    /// The neighbourhood's community mailbox for Tilo points (run by the community relay).
    pub boite_quartier: noyau::Boite,
    /// The assembly in progress (rotating presence QR), if any.
    pub assemblee: Option<assemblee::Assemblee>,
}

pub use assemblee::{Assemblee, VueAssemblee};
pub use avance::{VueGenre, VueReponse, VueVotation};

/// Fixed indices of the demo world.
pub mod qui {
    pub const ALICE: usize = 0;
    pub const BOB: usize = 1;
    pub const CAROLE: usize = 2;
    pub const DAVID: usize = 3;
    pub const EMMA: usize = 4;
    pub const FARID: usize = 5;
    pub const GAELLE: usize = 6;
    pub const HUGO: usize = 7;
    pub const TEL_ALICE: usize = 0;
    pub const NOEUD_ALICE: usize = 1;
    pub const RELAIS: usize = 9;
    pub const NOMBRE: usize = 8;
}

use qui::*;

impl Monde {
    /// Eight people, a personal node, a community relay. Nobody knows anyone yet.
    pub fn nouveau() -> Self {
        regler_heure_simulee(Some(DEBUT));
        let mut monde = Monde {
            heure: DEBUT,
            tour: 0,
            personnes: vec![],
            appareils: vec![],
            transferts: vec![],
            journal: vec![],
            decisions_annoncees: BTreeSet::new(),
            propositions: vec![],
            photo_exemple: None,
            sauvegardes: vec![],
            navigateur: Navigateur::nouveau(),
            boite_quartier: noyau::Boite::nouvelle(points::BOITE_QUARTIER, noyau::limites::ENVELOPPE_TRAVAIL_BITS)
                .expect("valid mailbox URL"),
            assemblee: None,
        };
        let gens = [
            ("Alice", "Alice Martin", true, "Lausanne", 46.5197, 6.6323),
            ("Bob", "Bob Favre", false, "Lausanne", 46.5130, 6.6290),
            ("Carole", "Carole Dubois", true, "Lausanne", 46.5310, 6.6440),
            ("David", "David Rochat", false, "Renens", 46.5390, 6.5880),
            ("Emma", "Emma Keller", true, "Pully", 46.5100, 6.6620),
            ("Farid", "Farid Benali", false, "Morges", 46.5110, 6.4980),
            ("Gaëlle", "Gaëlle Roux", true, "Vevey", 46.4620, 6.8430),
            ("Hugo", "Hugo Martin", false, "Yverdon", 46.7785, 6.6410),
        ];
        for (i, (prenom, nom, feminin, ville, lat, lon)) in gens.iter().enumerate() {
            let mut compte = Compte::creer(Box::new(StockageMemoire::nouveau()), nom, *lat, *lon).expect("account");
            compte.definir_position(*lat, *lon).expect("position");
            monde.sauvegardes.push(None);
            let tel = monde.appareils.len();
            monde.appareils.push(Appareil {
                nom: format!("Téléphone {}", de(prenom)),
                type_appareil: TypeAppareil::Telephone,
                proprietaire: Some(i),
                en_ligne: true,
                compte: Some(compte),
                hebergements: vec![],
                hors_service: false,
            });
            let mut appareils = vec![tel];
            if i == ALICE {
                let identite = monde.appareils[tel].compte.as_ref().unwrap().identite().clone();
                let noeud = Compte::avec_identite(Box::new(StockageMemoire::nouveau()), identite).expect("node");
                monde.appareils.push(Appareil {
                    nom: "Nœud perso d'Alice".into(),
                    type_appareil: TypeAppareil::NoeudPerso,
                    proprietaire: Some(i),
                    en_ligne: true,
                    compte: Some(noeud),
                    hebergements: vec![],
                    hors_service: false,
                });
                appareils.push(monde.appareils.len() - 1);
            }
            monde.personnes.push(Personne {
                nom: nom.to_string(),
                prenom: prenom.to_string(),
                feminin: *feminin,
                ville: ville.to_string(),
                appareils,
                debranchee: false,
            });
        }
        monde.appareils.push(Appareil {
            nom: "Relais communautaire".into(),
            type_appareil: TypeAppareil::Relais,
            proprietaire: None,
            en_ligne: true,
            compte: None,
            hebergements: vec![],
            hors_service: false,
        });
        monde.appareils.push(Appareil {
            nom: "Ordinateur".into(),
            type_appareil: TypeAppareil::Ordinateur,
            proprietaire: None,
            en_ligne: true,
            compte: None,
            hebergements: vec![],
            hors_service: false,
        });
        let hebergement = monde
            .compte(CAROLE)
            .preparer_hebergement(PERSISTANCE_DEPART_MS)
            .expect("hosting");
        monde.appareils[RELAIS].hebergements.push(hebergement);
        monde.noter(
            GenreEvenement::Information,
            "Huit personnes de Morges à Yverdon installent l'appli. Alice a un nœud perso ; Carole, nouvelle, reçoit 7 jours de persistance gratuite sur le relais communautaire.".into(),
        );
        monde
    }

    /// An already lively network, for playing freely without going through the tour.
    pub fn anime() -> Self {
        let mut m = Monde::nouveau();
        let rencontres = [
            (ALICE, BOB),
            (ALICE, EMMA),
            (EMMA, BOB),
            (ALICE, HUGO),
            (ALICE, DAVID),
            (ALICE, FARID),
            (ALICE, GAELLE),
            (BOB, CAROLE),
            (BOB, FARID),
            (BOB, DAVID),
            (DAVID, EMMA),
            (CAROLE, EMMA),
        ];
        for (a, b) in rencontres {
            let _ = m.rencontrer(a, b);
        }
        for (p, f) in [
            (ALICE, BOB),
            (EMMA, BOB),
            (ALICE, EMMA),
            (ALICE, HUGO),
            (ALICE, DAVID),
            (BOB, DAVID),
            (BOB, CAROLE),
            (ALICE, FARID),
            (ALICE, GAELLE),
        ] {
            let _ = m.parrainer(p, f);
        }
        let _ = m.classer(ALICE, HUGO, Some(Groupe::Famille), 1);
        let _ = m.classer(ALICE, FARID, Some(Groupe::Pro), 2);
        let _ = m.classer(ALICE, GAELLE, Some(Groupe::Pro), 3);
        let _ = m.classer(ALICE, BOB, Some(Groupe::Voisins), 1);
        let _ = m.classer(ALICE, EMMA, Some(Groupe::Voisins), 2);
        let _ = m.classer(EMMA, BOB, Some(Groupe::Voisins), 1);
        let _ = m.classer(EMMA, CAROLE, Some(Groupe::Voisins), 2);
        let _ = m.classer(EMMA, ALICE, Some(Groupe::Voisins), 2);
        let _ = m.parrainer(BOB, ALICE);
        let _ = m.publier(
            ALICE,
            "Je vends mon vélo de ville, 80 francs. #vélo",
            None,
            true,
            Audience::rayon(5),
        );
        let _ = m.publier(
            EMMA,
            "Premiers semis de tomates sur le balcon ! #potager #jardin",
            None,
            true,
            Audience::sujets(&["potager"]),
        );
        let _ = m.publier(
            CAROLE,
            "Qui aurait des graines de basilic à échanger ? #potager",
            None,
            true,
            Audience::sujets(&["potager"]),
        );
        let _ = m.publier(
            DAVID,
            "Sortie photo au lever du soleil à Ouchy dimanche, qui vient ? #photo",
            None,
            true,
            Audience::sujets(&["photo"]),
        );
        let _ = m.publier(
            EMMA,
            "Confitures maison, abricots du Valais, 6 francs le pot. #confiture",
            None,
            true,
            Audience::rayon(5),
        );
        if let Some(id) = m.post_qui_commence(EMMA, "Confitures maison") {
            let _ = m.basculer_vitrine(EMMA, &id);
        }
        let _ = m.suivre_quartier(CAROLE, Some(5));
        let _ = m.suivre(FARID, "rust", true);
        let _ = m.classer(HUGO, ALICE, Some(Groupe::Famille), 1);
        let _ = m.partager_position(ALICE, Some(1));
        let _ = m.partager_position(HUGO, Some(1));
        let _ = m.envoyer_message(BOB, ALICE, "Ton vélo est encore dispo ? Ma sœur est intéressée.");
        let _ = m.publier(
            GAELLE,
            "Atelier céramique ouvert samedi à Vevey. #céramique",
            None,
            true,
            Audience::sujets(&["céramique"]),
        );
        let _ = m.publier(
            HUGO,
            "Qui veut coder ensemble à distance ? Petit projet en #rust.",
            None,
            true,
            Audience::sujets(&["rust"]),
        );
        m.ajouter_publications_avancees();
        m.avancer(10 * MINUTE);
        m.journal.clear();
        m.noter(
            GenreEvenement::Information,
            "Réseau déjà animé : les huit voisins se connaissent en partie et ont publié quelques posts.".into(),
        );
        m
    }

    pub(crate) fn noter(&mut self, genre: GenreEvenement, texte: String) {
        self.journal.push(Evenement {
            heure: self.heure,
            genre,
            texte,
        });
        if self.journal.len() > 250 {
            self.journal.remove(0);
        }
    }

    pub(crate) fn appliquer_heure(&self) {
        regler_heure_simulee(Some(self.heure));
    }

    /// Index of a person's phone in the demo world.
    pub const fn telephone_de(personne: usize) -> usize {
        if personne == ALICE {
            TEL_ALICE
        } else {
            personne + 1
        }
    }

    pub fn telephone(&self, personne: usize) -> usize {
        self.personnes[personne].appareils[0]
    }

    pub fn compte(&self, personne: usize) -> &Compte {
        self.appareils[self.telephone(personne)].compte.as_ref().expect("phone")
    }

    pub(crate) fn compte_mut(&mut self, personne: usize) -> &mut Compte {
        let tel = self.telephone(personne);
        self.appareils[tel].compte.as_mut().expect("phone")
    }

    pub fn personne_de_cle(&self, cle: &noyau::CleAuteur) -> Option<usize> {
        (0..self.personnes.len()).find(|&p| self.compte(p).cle() == *cle)
    }

    fn prenom(&self, p: usize) -> String {
        self.personnes[p].prenom.clone()
    }

    pub(crate) fn verifier_actif(&self, personne: usize) -> Resultat<()> {
        if self.personnes[personne].debranchee {
            return Err(Erreur::Refus(format!(
                "{} a quitté le réseau",
                self.personnes[personne].prenom
            )));
        }
        Ok(())
    }

    pub fn distance_km(&self, a: usize, b: usize) -> Option<f64> {
        geohash::distance_km(&self.compte(a).identite().zone, &self.compte(b).identite().zone)
    }

    // --- Meetings, sponsorship, contacts ---

    /// Two people meet: `a` shows a meeting QR code, `b` scans it, both screens show the
    /// same 4 digits, both confirm, and the meeting is signed by both (proof of meeting).
    /// Returns the 4 digits.
    pub fn rencontrer(&mut self, a: usize, b: usize) -> Resultat<String> {
        let (_, sas, demi) = self.signer_rencontre(a, b)?;
        let rencontre = self.compte_mut(a).conclure_rencontre(&demi)?;
        self.compte_mut(b).finaliser_rencontre(&rencontre)?;
        let (na, nb) = (self.prenom(a), self.prenom(b));
        self.noter(
            GenreEvenement::Rencontre,
            format!("{na} et {nb} se rencontrent : {nb} scanne le QR code de {na}, leurs deux écrans affichent {sas}, ils confirment. La rencontre est signée par les deux."),
        );
        Ok(sas)
    }

    /// Meeting without network (two scans): `b` scans `a`'s code and shows its signed half;
    /// `a` scans it and countersigns. `b` gets the complete meeting at its next sync with `a`.
    pub fn rencontrer_sans_reseau(&mut self, a: usize, b: usize) -> Resultat<String> {
        let (cle_a, sas, _) = self.signer_rencontre(a, b)?;
        let code = self.compte_mut(b).rencontre_par_code(&cle_a)?;
        let demi = self.compte(a).lire_demi_rencontre(&code)?;
        self.compte_mut(a).conclure_rencontre(&demi)?;
        let (na, nb) = (self.prenom(a), self.prenom(b));
        self.noter(
            GenreEvenement::Rencontre,
            format!("{na} et {nb} se rencontrent sans réseau : deux scans, le code {sas} sur les deux écrans. {nb} recevra la rencontre signée à sa prochaine synchronisation avec {na}."),
        );
        Ok(sas)
    }

    /// Both scans and the SAS, up to `b`'s signed half (kept by `b`).
    fn signer_rencontre(&mut self, a: usize, b: usize) -> Resultat<(noyau::CleAuteur, String, noyau::DemiRencontre)> {
        self.appliquer_heure();
        self.verifier_actif(a)?;
        self.verifier_actif(b)?;
        if a == b {
            return Err(Erreur::Refus("on ne se rencontre pas soi-même".into()));
        }
        let code = self.compte_mut(a).commencer_rencontre(None)?.encoder()?;
        let ia = self.compte(b).lire_invitation_rencontre(&code)?;
        let ib = self.compte_mut(b).commencer_rencontre(None)?;
        self.compte(a).verifier_arrivee(&ia.contenu.nonce, &ib)?;
        let sas = noyau::rencontre::sas_invitations(&ia, &ib);
        let demi = self.compte_mut(b).repondre_rencontre(&ia, &ib)?;
        Ok((ia.contenu.cle, sas, demi))
    }


    /// `parrain` vouches for `filleul`, met in person.
    pub fn parrainer(&mut self, parrain: usize, filleul: usize) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(parrain)?;
        self.verifier_actif(filleul)?;
        let cle_filleul = self.compte(filleul).cle();
        if !self.compte(parrain).est_contact(&cle_filleul)? {
            return Err(Erreur::Refus("il faut d'abord se rencontrer".into()));
        }
        let invitation = self.compte(filleul).invitation_brute(None)?;
        let parrainage = self.compte_mut(parrain).parrainer(&invitation)?;
        self.compte_mut(filleul).recevoir_parrainage(&parrainage)?;
        let (np, nf) = (self.prenom(parrain), self.prenom(filleul));
        let garant = if self.personnes[parrain].feminin {
            "garante"
        } else {
            "garant"
        };
        let nombre = self.compte(filleul).parrainages_recus()?.len();
        let suite = if nombre > 1 {
            format!(" {nf} a maintenant {nombre} parrains.")
        } else {
            String::new()
        };
        self.noter(
            GenreEvenement::Rencontre,
            format!("{np} se porte {garant} {}.{suite}", de(&nf)),
        );
        Ok(())
    }

    /// Files a contact in a group, at a level (1 = close).
    pub fn classer(&mut self, personne: usize, cible: usize, groupe: Option<Groupe>, niveau: u8) -> Resultat<()> {
        let cle = self.compte(cible).cle();
        self.compte_mut(personne).classer(&cle, groupe, niveau)
    }

    /// `personne` sets private hashtags on `cible` (Pro or Acquaintances only).
    pub fn definir_etiquettes(&mut self, personne: usize, cible: usize, etiquettes: &[String]) -> Resultat<()> {
        let cle = self.compte(cible).cle();
        self.compte_mut(personne).definir_etiquettes(&cle, etiquettes).map(|_| ())
    }

    /// The hashtags `personne` uses, most used first.
    pub fn etiquettes_utilisees(&self, personne: usize) -> Vec<String> {
        self.compte(personne)
            .etiquettes_utilisees()
            .unwrap_or_default()
            .into_iter()
            .map(|(e, _)| e)
            .collect()
    }

    // --- Posts ---

    pub fn publier(
        &mut self,
        personne: usize,
        texte: &str,
        fichier: Option<&[u8]>,
        relayable: bool,
        audience: Audience,
    ) -> Resultat<Publication> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        let media = fichier.map(media::preparer).transpose()?;
        self.publier_media(personne, texte, media, fichier.map(|f| f.len()), relayable, audience)
    }

    pub fn publier_media(
        &mut self,
        personne: usize,
        texte: &str,
        media: Option<Media>,
        poids_fichier: Option<usize>,
        relayable: bool,
        audience: Audience,
    ) -> Resultat<Publication> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        let post = self
            .compte_mut(personne)
            .publier_media(texte, media, relayable, audience)?;
        let vue_media = post.contenu.media.as_ref().map(vue_media);
        let nom = self.prenom(personne);
        let detail = match (&vue_media, poids_fichier) {
            (Some(m), Some(avant)) => format!(
                " {} : {} → {}.",
                if m.est_gif { "GIF allégé" } else { "Photo allégée" },
                taille(avant),
                taille(m.octets)
            ),
            _ => String::new(),
        };
        let pour = post.contenu.audience.decrire();
        self.noter(
            GenreEvenement::Publication,
            format!("{nom} publie « {} » pour : {pour}.{detail}", extrait(texte)),
        );
        let audience = &post.contenu.audience;
        if (audience.publie_au_quartier() || !audience.sujets.is_empty()) && self.parrains(personne).is_empty() {
            let ou = if audience.publie_au_quartier() {
                "dans « Autour de moi »"
            } else {
                "sur les sujets publics"
            };
            self.noter(
                GenreEvenement::Information,
                format!("{nom} n'est encore parrainé·e par personne : seuls ses contacts verront ce post, il ne part pas {ou}. Un parrain doit d'abord se porter garant."),
            );
        }
        Ok(Publication {
            poids_fichier,
            poids_post: post.poids(),
            media: vue_media,
        })
    }

    pub fn relayer(&mut self, personne: usize, id: &str, commentaire: &str) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        let post = self.trouver(personne, id)?;
        let relais = self.compte_mut(personne).relayer(&post, commentaire)?;
        let nom = self.prenom(personne);
        let auteur = post
            .racine()
            .contenu
            .nom_auteur
            .split(' ')
            .next()
            .unwrap_or("")
            .to_string();
        let rayon = post
            .racine()
            .contenu
            .audience
            .rayon_km
            .map(|r| format!(", dans un rayon de {r} km autour {}", de(&auteur)))
            .unwrap_or_default();
        self.noter(
            GenreEvenement::Publication,
            format!(
                "{nom} relaie le post {} vers ses contacts (relais {} sur {RELAIS_MAX}){rayon}.",
                de(&auteur),
                relais.profondeur()
            ),
        );
        Ok(())
    }

    /// Edits one of my posts. If a jury had asked for an edit, the post comes back.
    pub fn modifier(&mut self, personne: usize, id: &str, texte: &str) -> Resultat<()> {
        self.appliquer_heure();
        let revient = self.compte(personne).statut(id)? == Some(Statut::Moderation);
        self.compte_mut(personne).modifier(id, texte, None)?;
        let nom = self.prenom(personne);
        let suite = if revient {
            " Un jury l'avait demandé : la nouvelle version est de nouveau visible."
        } else {
            " Toutes les copies et les relais se mettent à jour."
        };
        self.noter(
            GenreEvenement::Publication,
            format!("{nom} modifie son post : « {} ».{suite}", extrait(texte)),
        );
        Ok(())
    }

    pub fn suspendre(&mut self, personne: usize, id: &str, oui: bool) -> Resultat<()> {
        self.appliquer_heure();
        self.compte_mut(personne).suspendre(id, oui)?;
        let nom = self.prenom(personne);
        let texte = if oui {
            format!(
                "{nom} suspend un de ses posts : il disparaît chez tout le monde au prochain échange, relais compris."
            )
        } else {
            format!("{nom} réactive un post suspendu.")
        };
        self.noter(GenreEvenement::Publication, texte);
        Ok(())
    }

    pub fn retirer(&mut self, personne: usize, id: &str) -> Resultat<()> {
        self.appliquer_heure();
        self.compte_mut(personne).retirer(id)?;
        let nom = self.prenom(personne);
        self.noter(
            GenreEvenement::Publication,
            format!("{nom} supprime un de ses posts, partout."),
        );
        Ok(())
    }

    pub fn basculer_vitrine(&mut self, personne: usize, id: &str) -> Resultat<bool> {
        self.appliquer_heure();
        let dedans = self.compte_mut(personne).basculer_vitrine(id)?;
        let nom = self.prenom(personne);
        let texte = if dedans {
            format!("{nom} range un post dans sa vitrine : il échappera à l'expiration.")
        } else {
            format!("{nom} retire un post de sa vitrine : il expirera comme les autres, et disparaît tout de suite s'il a plus de 7 jours.")
        };
        self.noter(GenreEvenement::Publication, texte);
        Ok(dedans)
    }

    /// The master switch: the whole profile paused, or active again.
    pub fn mettre_en_pause(&mut self, personne: usize, oui: bool) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        self.compte_mut(personne).mettre_en_pause(oui)?;
        let nom = self.prenom(personne);
        let texte = if oui {
            format!("{nom} met son profil en pause : ses posts et son profil disparaissent chez tous ses contacts au prochain échange.")
        } else {
            format!("{nom} réactive son profil : ses posts réapparaissent.")
        };
        self.noter(GenreEvenement::Protection, texte);
        Ok(())
    }

    pub fn en_pause(&self, personne: usize) -> bool {
        self.compte(personne).en_pause().unwrap_or(false)
    }

    // --- Protection ---

    pub fn masquer(&mut self, personne: usize, cible: usize, oui: bool) -> Resultat<()> {
        self.appliquer_heure();
        let cle = self.compte(cible).cle();
        self.compte_mut(personne).masquer(&cle, oui)?;
        let (n, c) = (self.prenom(personne), self.prenom(cible));
        let texte = if oui {
            format!("{n} masque {c} : ses posts ne s'affichent plus chez {n}, sans que {c} le sache.")
        } else {
            format!("{n} ne masque plus {c}.")
        };
        self.noter(GenreEvenement::Protection, texte);
        Ok(())
    }

    pub fn restreindre(&mut self, personne: usize, cible: usize, oui: bool) -> Resultat<()> {
        self.appliquer_heure();
        let cle = self.compte(cible).cle();
        self.compte_mut(personne).restreindre(&cle, oui)?;
        let (n, c) = (self.prenom(personne), self.prenom(cible));
        let texte = if oui {
            format!("{n} restreint {c} : plus rien ne lui est envoyé, et ce que {c} avait déjà reçu disparaît au prochain échange.")
        } else {
            format!("{n} ne restreint plus {c}.")
        };
        self.noter(GenreEvenement::Protection, texte);
        Ok(())
    }

    // --- Topics ---

    pub fn suivre(&mut self, personne: usize, sujet: &str, oui: bool) -> Resultat<()> {
        self.appliquer_heure();
        self.compte_mut(personne).suivre(sujet, oui)?;
        let (n, s) = (self.prenom(personne), noyau::normaliser_sujet(sujet));
        let texte = if oui {
            format!("{n} suit le sujet #{s} : les posts publiés sur ce sujet lui arrivent, même de gens qu'il ou elle ne connaît pas.")
        } else {
            format!("{n} ne suit plus #{s}.")
        };
        self.noter(GenreEvenement::Sujet, texte);
        Ok(())
    }

    pub fn sujets_suivis(&self, personne: usize) -> Vec<String> {
        self.compte(personne).sujets_suivis().unwrap_or_default()
    }

    pub fn groupes_interets(&self, personne: usize) -> Vec<(String, Vec<String>)> {
        self.compte(personne).groupes_interets().unwrap_or_default()
    }

    pub fn definir_groupe_interets(&mut self, personne: usize, nom: &str, tags: &[String]) -> Resultat<()> {
        self.compte_mut(personne).definir_groupe_interets(nom, tags)
    }

    /// Propose a contact to someone met on a topic.
    pub fn proposer_contact(&mut self, de_qui: usize, a: usize) -> Resultat<()> {
        self.verifier_actif(de_qui)?;
        self.verifier_actif(a)?;
        let cle = self.compte(a).cle();
        if self.compte(de_qui).est_contact(&cle)? {
            return Err(Erreur::Refus("vous êtes déjà en contact".into()));
        }
        if !self.propositions.contains(&(de_qui, a)) {
            self.propositions.push((de_qui, a));
        }
        let (d, x) = (self.prenom(de_qui), self.prenom(a));
        self.noter(
            GenreEvenement::Sujet,
            format!("{d} propose à {x} de faire connaissance."),
        );
        Ok(())
    }

    pub fn propositions_pour(&self, personne: usize) -> Vec<usize> {
        self.propositions
            .iter()
            .filter(|(_, a)| *a == personne)
            .map(|(d, _)| *d)
            .collect()
    }

    pub fn repondre_proposition(&mut self, personne: usize, de_qui: usize, accepte: bool) -> Resultat<()> {
        self.appliquer_heure();
        self.propositions.retain(|&(d, a)| !(d == de_qui && a == personne));
        let (n, d) = (self.prenom(personne), self.prenom(de_qui));
        if accepte {
            let ia = self.compte(personne).invitation_brute(None)?;
            let id = self.compte(de_qui).invitation_brute(None)?;
            self.compte_mut(personne).ajouter_contact_en_ligne(&id)?;
            self.compte_mut(de_qui).ajouter_contact_en_ligne(&ia)?;
            self.noter(GenreEvenement::Sujet, format!("{n} accepte : {n} et {d} sont en contact, marqués « connus en ligne » tant qu'ils ne se sont pas rencontrés."));
        } else {
            self.noter(GenreEvenement::Sujet, format!("{n} décline la proposition {}.", de(&d)));
        }
        Ok(())
    }

    // --- Devices ---

    pub fn basculer_en_ligne(&mut self, appareil: usize) {
        if self.appareils[appareil].hors_service {
            return;
        }
        let app = &mut self.appareils[appareil];
        app.en_ligne = !app.en_ligne;
        let texte = match (app.type_appareil, app.en_ligne) {
            (TypeAppareil::Telephone, false) => format!("{} se met en veille.", app.nom),
            (TypeAppareil::Telephone, true) => format!("{} se réveille et rattrape les nouveautés.", app.nom),
            (_, false) => format!("{} est débranché.", app.nom),
            (_, true) => format!("{} est rebranché.", app.nom),
        };
        self.noter(GenreEvenement::Appareil, texte);
    }

    pub fn regler_en_ligne(&mut self, appareil: usize, en_ligne: bool) {
        if self.appareils[appareil].en_ligne != en_ligne {
            self.basculer_en_ligne(appareil);
        }
    }

    pub fn debrancher(&mut self, personne: usize) -> Resultat<()> {
        self.appliquer_heure();
        self.verifier_actif(personne)?;
        let cle = self.compte(personne).cle();
        for &app in &self.personnes[personne].appareils.clone() {
            self.appareils[app].en_ligne = false;
            self.appareils[app].hors_service = true;
        }
        self.appareils[RELAIS].hebergements.retain(|h| h.proprietaire != cle);
        let mut effaces = 0;
        for (i, app) in self.appareils.iter_mut().enumerate() {
            if self.personnes[personne].appareils.contains(&i) {
                continue;
            }
            if let Some(compte) = app.compte.as_mut() {
                effaces += compte.oublier(&cle)?;
            }
        }
        self.propositions.retain(|&(d, a)| d != personne && a != personne);
        self.personnes[personne].debranchee = true;
        let nom = self.prenom(personne);
        let detail = if effaces == 0 {
            "il n'avait plus de posts en circulation".to_string()
        } else {
            format!(
                "{} {} illisible{} chez les autres",
                pluriel(effaces, "copie", "copies"),
                if effaces > 1 { "deviennent" } else { "devient" },
                if effaces > 1 { "s" } else { "" }
            )
        };
        self.noter(
            GenreEvenement::Expiration,
            format!(
                "{nom} débranche son compte : {detail}. Il ne reste rien {} dans le réseau.",
                de(&nom)
            ),
        );
        Ok(())
    }

    // --- Time and network ---

    pub fn avancer(&mut self, duree: u64) {
        self.heure += duree;
        self.appliquer_heure();
        self.tour_de_synchro();
    }

    pub fn tour_de_synchro(&mut self) {
        self.appliquer_heure();
        self.tour += 1;
        self.synchro_interne();
        self.synchro_hebergements();
        self.synchro_contacts();
        self.synchro_points();
        self.synchro_boite();
        self.synchro_sujets();
        self.expirations();
        self.annoncer_decisions();
        let tour = self.tour;
        self.transferts.retain(|t| t.tour + 3 > tour);
    }

    /// The personal node becomes a faithful copy of the phone (when both are online).
    fn synchro_interne(&mut self) {
        for p in 0..self.personnes.len() {
            let apps: Vec<usize> = self.personnes[p]
                .appareils
                .iter()
                .copied()
                .filter(|&a| self.appareils[a].en_ligne)
                .collect();
            if apps.len() < 2 || apps[0] != self.telephone(p) {
                continue;
            }
            let (tel, noeud) = (apps[0], apps[1]);
            let (a, b) = deux_mut(&mut self.appareils, tel, noeud);
            let ajoutes = b
                .compte
                .as_mut()
                .unwrap()
                .repliquer_depuis(a.compte.as_ref().unwrap())
                .unwrap_or(0);
            if ajoutes > 0 {
                self.transferts.push(Transfert {
                    de: tel,
                    vers: noeud,
                    genre: GenreTransfert::Interne,
                    nombre: ajoutes,
                    tour: self.tour,
                });
            }
        }
    }

    fn synchro_hebergements(&mut self) {
        if !self.appareils[RELAIS].en_ligne {
            return;
        }
        for i in 0..self.appareils[RELAIS].hebergements.len() {
            let (cle, expire_le) = {
                let h = &self.appareils[RELAIS].hebergements[i];
                (h.proprietaire, h.expire_le)
            };
            let Some(p) = self.personne_de_cle(&cle) else { continue };
            let tel = self.telephone(p);
            if !self.appareils[tel].en_ligne || expire_le <= self.heure {
                continue;
            }
            let Ok(mut copie) = self.compte(p).preparer_hebergement(0) else {
                continue;
            };
            copie.expire_le = expire_le;
            let avant = self.appareils[RELAIS].hebergements[i].posts.len();
            let change = copie.posts.len() != avant
                || copie.manifestes.len() != self.appareils[RELAIS].hebergements[i].manifestes.len();
            let nombre = copie.posts.len().saturating_sub(avant);
            self.appareils[RELAIS].hebergements[i] = copie;
            if change {
                self.transferts.push(Transfert {
                    de: tel,
                    vers: RELAIS,
                    genre: GenreTransfert::Hebergement,
                    nombre,
                    tour: self.tour,
                });
            }
        }
    }

    /// Which device can answer on behalf of this person?
    fn serveur_pour(&self, personne: usize) -> Option<usize> {
        if self.personnes[personne].debranchee {
            return None;
        }
        for &app in &self.personnes[personne].appareils {
            if self.appareils[app].en_ligne {
                return Some(app);
            }
        }
        let cle = self.compte(personne).cle();
        let relais = &self.appareils[RELAIS];
        if relais.en_ligne && relais.hebergements.iter().any(|h| h.proprietaire == cle && h.actif()) {
            return Some(RELAIS);
        }
        None
    }

    fn reponse_de(
        &mut self,
        serveur: usize,
        auteur: &noyau::CleAuteur,
        demande: &noyau::Demande,
        client: usize,
    ) -> Option<noyau::Reponse> {
        let app = &mut self.appareils[serveur];
        // An account also takes the sealed envelopes the requester hands over (two hops).
        if let Some(compte) = app.compte.as_mut() {
            return Some(compte.servir(demande, &contexte(serveur), &contexte(client)));
        }
        let source: &dyn Source = app.hebergements.iter().find(|h| h.proprietaire == *auteur)?;
        Some(synchro::repondre(
            source,
            demande,
            &contexte(serveur),
            &contexte(client),
        ))
    }

    fn synchro_contacts(&mut self) {
        for lecteur in 0..self.personnes.len() {
            let tel = self.telephone(lecteur);
            if !self.appareils[tel].en_ligne || self.personnes[lecteur].debranchee {
                continue;
            }
            let compte = self.compte(lecteur);
            let contacts = compte.contacts().unwrap_or_default();
            let masques = compte.liste(Liste::Masques).unwrap_or_default();
            for contact in contacts {
                if masques.contains(&contact.cle) {
                    continue; // hidden: its posts are not even downloaded any more
                }
                let Some(auteur) = self.personne_de_cle(&contact.cle) else {
                    continue;
                };
                let Some(serveur) = self.serveur_pour(auteur) else {
                    continue;
                };
                let Ok(demande) = self
                    .compte(lecteur)
                    .demande(contact.cle, &contexte(serveur), &contexte(tel))
                else {
                    continue;
                };
                let Some(reponse) = self.reponse_de(serveur, &contact.cle, &demande, tel) else {
                    continue;
                };
                let refus = matches!(reponse, noyau::Reponse::Refus(_));
                let etait_en_pause = contact.en_pause;
                match self.compte_mut(lecteur).integrer(contact.cle, reponse) {
                    Ok(bilan) => {
                        let maintenant_en_pause = self
                            .compte(lecteur)
                            .contact(&contact.cle)
                            .ok()
                            .flatten()
                            .is_some_and(|c| c.en_pause);
                        if bilan.nouveaux > 0 {
                            self.transferts.push(Transfert {
                                de: serveur,
                                vers: tel,
                                genre: GenreTransfert::Posts,
                                nombre: bilan.nouveaux,
                                tour: self.tour,
                            });
                            let via = match self.appareils[serveur].type_appareil {
                                TypeAppareil::Telephone => String::new(),
                                TypeAppareil::NoeudPerso => format!(
                                    ", servi par le nœud perso {} (son téléphone dort)",
                                    de(&self.prenom(auteur))
                                ),
                                TypeAppareil::Relais | TypeAppareil::Ordinateur => format!(
                                    ", servi par le relais communautaire qui héberge {} quelques jours",
                                    self.prenom(auteur)
                                ),
                            };
                            let texte = format!(
                                "{} reçoit {} {}{via}.",
                                self.prenom(lecteur),
                                pluriel(bilan.nouveaux, "nouveau post", "nouveaux posts"),
                                de(&self.prenom(auteur))
                            );
                            self.noter(GenreEvenement::Reception, texte);
                        }
                        if bilan.enveloppes > 0 {
                            let texte = format!(
                                "{} reçoit {} scellée{} portée{} par {} (contact commun : elle ne peut pas la lire).",
                                self.prenom(lecteur),
                                pluriel(bilan.enveloppes, "enveloppe", "enveloppes"),
                                if bilan.enveloppes > 1 { "s" } else { "" },
                                if bilan.enveloppes > 1 { "s" } else { "" },
                                self.prenom(auteur)
                            );
                            self.noter(GenreEvenement::Message, texte);
                        }
                        if bilan.messages > 0 {
                            self.transferts.push(Transfert {
                                de: serveur,
                                vers: tel,
                                genre: GenreTransfert::Message,
                                nombre: bilan.messages,
                                tour: self.tour,
                            });
                            let texte = format!(
                                "{} reçoit {} {}, directement de son appareil.",
                                self.prenom(lecteur),
                                pluriel(bilan.messages, "message", "messages"),
                                de(&self.prenom(auteur))
                            );
                            self.noter(GenreEvenement::Message, texte);
                        }
                        if bilan.retires > 0 {
                            self.transferts.push(Transfert {
                                de: serveur,
                                vers: tel,
                                genre: GenreTransfert::Retraits,
                                nombre: bilan.retires,
                                tour: self.tour,
                            });
                            let pourquoi = if maintenant_en_pause && !etait_en_pause {
                                " (profil en pause)"
                            } else {
                                ""
                            };
                            let auteur_prenom = self.prenom(auteur);
                            let que = if auteur_prenom.starts_with(['A', 'E', 'I', 'O', 'U', 'Y', 'É', 'H']) {
                                "qu'"
                            } else {
                                "que "
                            };
                            let texte = format!(
                                "{} efface {} {} {que}{auteur_prenom} ne montre plus{pourquoi}.",
                                self.prenom(lecteur),
                                pluriel(bilan.retires, "copie", "copies"),
                                if bilan.retires > 1 { "de posts" } else { "d'un post" },
                            );
                            self.noter(GenreEvenement::Reception, texte);
                        }
                    }
                    Err(_) if refus => {
                        self.transferts.push(Transfert {
                            de: serveur,
                            vers: tel,
                            genre: GenreTransfert::Refus,
                            nombre: 0,
                            tour: self.tour,
                        });
                    }
                    Err(_) => {}
                }
            }
        }
    }

    /// Topics: each phone receives what people it does not know publish
    /// on the topics it follows. (Real app: peer-to-peer rooms, one per topic.)
    fn synchro_sujets(&mut self) {
        for lecteur in 0..self.personnes.len() {
            let tel = self.telephone(lecteur);
            if !self.appareils[tel].en_ligne || self.personnes[lecteur].debranchee {
                continue;
            }
            let mut canaux: Vec<Canal> = self.sujets_suivis(lecteur).into_iter().map(Canal::Sujet).collect();
            if self.quartier(lecteur).is_some() {
                canaux.push(Canal::Quartier);
            }
            canaux.extend(
                self.compte(lecteur)
                    .points_suivis()
                    .unwrap_or_default()
                    .into_iter()
                    .map(Canal::Point),
            );
            for canal in canaux {
                for auteur in 0..self.personnes.len() {
                    if auteur == lecteur {
                        continue;
                    }
                    let Some(serveur) = self.serveur_pour(auteur) else {
                        continue;
                    };
                    let Some(compte_serveur) = self.appareils[serveur].compte.as_ref() else {
                        continue;
                    };
                    let Ok(publications) = compte_serveur.publications(&canal) else {
                        continue;
                    };
                    let cle = self.compte(auteur).cle();
                    if let Ok(bilan) = self.compte_mut(lecteur).integrer_canal(&canal, cle, publications) {
                        if bilan.nouveaux > 0 {
                            self.transferts.push(Transfert {
                                de: serveur,
                                vers: tel,
                                genre: GenreTransfert::Sujet,
                                nombre: bilan.nouveaux,
                                tour: self.tour,
                            });
                            let texte = match &canal {
                                Canal::Sujet(sujet) => format!(
                                    "{} reçoit {} {} sur #{sujet}, sans le ou la connaître.",
                                    self.prenom(lecteur),
                                    pluriel(bilan.nouveaux, "post", "posts"),
                                    de(&self.prenom(auteur))
                                ),
                                Canal::Quartier => format!(
                                    "{} reçoit {} {}, voisin·e publié·e « à la ronde » (Autour de moi).",
                                    self.prenom(lecteur),
                                    pluriel(bilan.nouveaux, "post", "posts"),
                                    de(&self.prenom(auteur))
                                ),
                                Canal::Point(id) => format!(
                                    "{} reçoit {} {} dans le point « {} ».",
                                    self.prenom(lecteur),
                                    pluriel(bilan.nouveaux, "post", "posts"),
                                    de(&self.prenom(auteur)),
                                    self.titre_point(lecteur, id)
                                ),
                            };
                            self.noter(GenreEvenement::Sujet, texte);
                        }
                    }
                }
            }
        }
    }

    fn expirations(&mut self) {
        let mut total = 0;
        for app in self.appareils.iter_mut() {
            if let Some(compte) = app.compte.as_mut() {
                total += compte.purger().unwrap_or(0);
            }
        }
        if total > 0 {
            self.noter(
                GenreEvenement::Expiration,
                format!(
                    "{} de posts de plus de 7 jours {} des appareils. Seuls les posts en vitrine restent.",
                    pluriel(total, "copie", "copies"),
                    if total > 1 { "disparaissent" } else { "disparaît" }
                ),
            );
        }
        let heure = self.heure;
        let expires: Vec<String> = self.appareils[RELAIS]
            .hebergements
            .iter()
            .filter(|h| h.expire_le <= heure)
            .map(|h| h.nom.clone())
            .collect();
        self.appareils[RELAIS].hebergements.retain(|h| h.expire_le > heure);
        for nom in expires {
            self.noter(
                GenreEvenement::Expiration,
                format!("La persistance offerte à {nom} sur le relais a expiré. Ses posts restent disponibles quand son téléphone est en ligne ; un nœud perso ou un proche peut prendre le relais."),
            );
        }
    }

    // --- Reads for the interface ---

    pub fn heure(&self) -> u64 {
        self.heure
    }

    pub(crate) fn trouver(&self, personne: usize, id: &str) -> Resultat<Post> {
        self.compte(personne)
            .fil_complet(usize::MAX)?
            .into_iter()
            .find(|p| p.id() == id)
            .ok_or_else(|| Erreur::Refus("post introuvable".into()))
    }

    pub fn est_contact(&self, a: usize, b: usize) -> bool {
        let cle = self.compte(b).cle();
        self.compte(a).est_contact(&cle).unwrap_or(false)
    }

    /// A person's feed. `filtre`: keep only posts carrying one of these hashtags;
    /// the special filter `FILTRE_AUTOUR` keeps what is published "à la ronde" (radius-limited) near me.
    pub fn fil(&self, personne: usize, filtre: Option<&[String]>) -> Vec<VuePost> {
        self.appliquer_heure();
        self.compte(personne)
            .fil(200)
            .unwrap_or_default()
            .iter()
            .filter(|post| !self.reponse_rangee(personne, post))
            .filter(|post| {
                let Some(f) = filtre else { return true };
                let racine = post.racine();
                let hashtags = post.hashtags();
                let sujets = &racine.contenu.audience.sujets;
                f.iter().any(|t| {
                    hashtags.contains(t)
                        || sujets.contains(t)
                        || (t == FILTRE_AUTOUR && racine.contenu.audience.rayon_km.is_some())
                })
            })
            .filter_map(|post| self.vue_post(personne, post))
            .collect()
    }

    /// What the interface shows for a post, as seen by `personne` (`None` if they re-reported it).
    pub fn vue_post(&self, personne: usize, post: &Post) -> Option<VuePost> {
        let compte = self.compte(personne);
        {
            {
                let racine = post.racine();
                let racine_id = racine.id();
                let hashtags = post.hashtags();
                let confiance = compte.confiance(post).ok();
                let (texte_confiance, direct, via_sujet) = match &confiance {
                    Some(c) => (
                        formater_confiance(c),
                        matches!(c.lien, Lien::Contact | Lien::ContactAConfirmer | Lien::Moi | Lien::ContactEnLigne),
                        matches!(c.lien, Lien::ViaSujet(_) | Lien::ViaQuartier),
                    ),
                    None => (String::new(), false, false),
                };
                let id = post.id();
                let de_moi = post.contenu.auteur == compte.cle();
                let statut = if de_moi {
                    compte.statut(&id).ok().flatten()
                } else {
                    None
                };
                let decision = compte
                    .decision(&noyau::jury::id_dossier(&racine_id))
                    .ok()
                    .flatten();
                let juge = decision.as_ref().is_some_and(|d| d.issue == noyau::Choix::Maintenir);
                let etat = match statut {
                    Some(Statut::Suspendu) => Some("Suspendu par vous : invisible pour les autres".to_string()),
                    Some(Statut::Moderation) => Some(match decision.map(|d| d.issue) {
                        Some(noyau::Choix::Modifier(p)) => {
                            format!("Un jury demande une modification : « {p} »")
                        }
                        _ => "Un jury demande une modification : invisible pour les autres".to_string(),
                    }),
                    _ => None,
                };
                let peut = compte.peut_relayer(post);
                let en_vitrine = compte.en_vitrine(post).unwrap_or(false);
                let age = self.heure.saturating_sub(post.contenu.horodatage);
                let raison = peut.as_ref().err().map(|e| premiere_majuscule(&e.to_string()));
                Some(VuePost {
                    id,
                    id_origine: racine_id,
                    auteur: racine.contenu.nom_auteur.clone(),
                    auteur_personne: self.personne_de_cle(&racine.contenu.auteur),
                    texte: racine.contenu.texte.clone(),
                    media: racine.contenu.media.as_ref().map(vue_media),
                    relayable: racine.contenu.relayable,
                    audience: racine.contenu.audience.decrire(),
                    sujets: racine.contenu.audience.sujets.clone(),
                    hashtags,
                    horodatage: post.contenu.horodatage,
                    chaine: post.chaine_relais(),
                    commentaire: post
                        .contenu
                        .relais_de
                        .as_ref()
                        .map(|_| post.contenu.texte.clone())
                        .filter(|t| !t.is_empty()),
                    confiance: texte_confiance,
                    lien_direct: direct,
                    via_sujet,
                    de_moi,
                    modifie: racine.contenu.remplace.is_some(),
                    en_vitrine,
                    suspendu: statut == Some(Statut::Suspendu),
                    en_moderation: statut == Some(Statut::Moderation),
                    etat,
                    peut_relayer: peut.is_ok() && !de_moi,
                    raison_pas_relais: raison,
                    juge_acceptable: juge,
                    expire_dans: if en_vitrine {
                        None
                    } else {
                        Some(post.duree_vie().saturating_sub(age))
                    },
                    poids: post.poids(),
                    langue: post.langue(),
                    genre: self.vue_genre(personne, racine),
                })
            }
        }
    }

    pub fn media(&self, personne: usize, id_origine: &str) -> Option<Vec<u8>> {
        self.compte(personne)
            .fil_complet(usize::MAX)
            .ok()?
            .into_iter()
            .map(|p| p.racine().clone())
            .find(|r| r.id() == id_origine)
            .and_then(|r| r.contenu.media.map(|m| m.donnees))
    }

    pub fn contacts(&self, personne: usize) -> Vec<VueContact> {
        let compte = self.compte(personne);
        let masques = compte.liste(Liste::Masques).unwrap_or_default();
        let restreints = compte.liste(Liste::Restreints).unwrap_or_default();
        compte
            .contacts()
            .unwrap_or_default()
            .into_iter()
            .map(|c| {
                let p = self.personne_de_cle(&c.cle);
                VueContact {
                    personne: p,
                    ville: p.map(|p| self.personnes[p].ville.clone()).unwrap_or_default(),
                    distance_km: geohash::distance_km(&compte.identite().zone, &c.zone),
                    parrains: c.parrainages.iter().map(|x| x.contenu.nom_parrain.clone()).collect(),
                    groupe: c.groupe,
                    niveau: c.niveau,
                    en_vrai: c.rencontre_prouvee(),
                    a_confirmer: c.a_confirmer(),
                    en_attente: compte.rencontre_en_attente(&c.cle).unwrap_or(false),
                    rencontre_le: c.rencontre.as_ref().map(|r| r.horodatage()),
                    en_pause: c.en_pause,
                    masque: masques.contains(&c.cle),
                    restreint: restreints.contains(&c.cle),
                    etiquettes: compte.etiquettes(&c.cle).unwrap_or_default(),
                    etiquetable: noyau::etiquettes::groupe_etiquetable(c.groupe),
                    ajoute_le: compte.contact_ajoute_le(&c.cle).ok().flatten(),
                    recent: compte.contacts_recents().unwrap_or_default().iter().any(|r| r.cle == c.cle),
                    a_classer: compte.contact_a_classer(&c.cle).unwrap_or(false),
                    nom: c.nom,
                }
            })
            .collect()
    }

    pub fn zone(&self, personne: usize) -> String {
        self.compte(personne).identite().zone.clone()
    }

    pub fn parrains(&self, personne: usize) -> Vec<String> {
        self.compte(personne)
            .parrainages_recus()
            .unwrap_or_default()
            .iter()
            .map(|p| p.contenu.nom_parrain.clone())
            .collect()
    }

    pub fn stockage(&self, appareil: usize) -> (usize, usize) {
        let app = &self.appareils[appareil];
        match &app.compte {
            Some(c) => {
                let posts = c.depot().posts(usize::MAX).unwrap_or_default();
                (posts.len(), posts.iter().map(|p| p.poids()).sum())
            }
            None => (
                app.hebergements.iter().map(|h| h.posts.len()).sum(),
                app.hebergements.iter().map(|h| h.poids()).sum(),
            ),
        }
    }

    pub fn hebergements(&self) -> Vec<(String, u64)> {
        self.appareils[RELAIS]
            .hebergements
            .iter()
            .map(|h| {
                let prenom = self
                    .personne_de_cle(&h.proprietaire)
                    .map(|p| self.prenom(p))
                    .unwrap_or_else(|| h.nom.clone());
                (prenom, h.expire_le.saturating_sub(self.heure))
            })
            .collect()
    }

    pub fn transferts_du_tour(&self) -> Vec<Transfert> {
        self.transferts
            .iter()
            .filter(|t| t.tour == self.tour)
            .cloned()
            .collect()
    }

    /// Identifier of the most recent post in `personne`'s feed whose text starts with `debut`.
    pub fn post_qui_commence(&self, personne: usize, debut: &str) -> Option<String> {
        let fil = self.fil(personne, None);
        let candidats: Vec<&VuePost> = fil.iter().filter(|v| v.texte.starts_with(debut)).collect();
        // My own original post first (not a relay), otherwise the most recent.
        candidats
            .iter()
            .find(|v| v.de_moi && v.chaine.is_empty())
            .or(candidats.first())
            .map(|v| v.id.clone())
    }
}

fn deux_mut<T>(v: &mut [T], a: usize, b: usize) -> (&mut T, &mut T) {
    assert_ne!(a, b);
    if a < b {
        let (gauche, droite) = v.split_at_mut(b);
        (&mut gauche[a], &mut droite[0])
    } else {
        let (gauche, droite) = v.split_at_mut(a);
        (&mut droite[0], &mut gauche[b])
    }
}

fn vue_media(m: &Media) -> VueMedia {
    VueMedia {
        est_gif: m.type_media == noyau::TypeMedia::Gif,
        largeur: m.largeur,
        hauteur: m.hauteur,
        octets: m.donnees.len(),
    }
}

fn premiere_majuscule(texte: &str) -> String {
    let mut c = texte.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn formater_confiance(c: &noyau::Confiance) -> String {
    let prenoms: Vec<&str> = c.parrains.iter().map(|n| n.split(' ').next().unwrap_or(n)).collect();
    let parrains = if prenoms.is_empty() {
        String::new()
    } else {
        format!(" · parrainé·e par {}", prenoms.join(", "))
    };
    match &c.lien {
        Lien::Moi => format!("Vous{parrains}"),
        Lien::Contact => format!("Contact direct{parrains}"),
        Lien::ContactAConfirmer => format!("Contact direct, rencontre à confirmer{parrains}"),
        Lien::ContactEnLigne => format!("Connu·e en ligne, pas encore rencontré·e{parrains}"),
        Lien::ConnuVia(nom) => format!(
            "Pas encore un contact · connu·e via {}",
            nom.split(' ').next().unwrap_or(nom)
        ),
        Lien::ViaSujet(s) => format!("Inconnu·e · via #{s}{parrains}"),
        Lien::ViaQuartier => format!("Voisin·e · via « Autour de moi »{parrains}"),
        Lien::ViaPoint(t) => format!("Inconnu·e · via le point « {t} »{parrains}"),
        Lien::Passage { .. } => "Contact de passage : vous ne connaissez pas cette personne".into(),
        Lien::Inconnu => "Inconnu·e".into(),
    }
}

/// "d'Alice", "de Bob" (French elision).
pub fn de(nom: &str) -> String {
    match nom.chars().next() {
        Some(c) if "AEIOUYÉÈÊHaeiouyéèêh".contains(c) => format!("d'{nom}"),
        _ => format!("de {nom}"),
    }
}

pub fn pluriel(n: usize, singulier: &str, pluriel: &str) -> String {
    format!("{n} {}", if n > 1 { pluriel } else { singulier })
}

pub fn taille(octets: usize) -> String {
    if octets < 1024 {
        format!("{octets} o")
    } else if octets < 1024 * 1024 {
        format!("{} Ko", octets / 1024)
    } else {
        format!("{:.1} Mo", octets as f64 / 1_048_576.0).replace('.', ",")
    }
}

pub(crate) fn extrait(texte: &str) -> String {
    let t: String = texte.chars().take(56).collect();
    if texte.chars().count() > 56 {
        format!("{t}…")
    } else if t.is_empty() {
        "photo".into()
    } else {
        t
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_jury;
