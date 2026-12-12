//! Community mailbox (`docs/design/points-tilo.md` §7, step 18): what a `noeud` in relay mode
//! does for Tilo points, transport-independent like `synchro.rs`.
//!
//! A point may list up to two mailboxes (`ContenuPoint::boites`, https URLs of community
//! relays, never a personal address). A mailbox:
//! - keeps the **public payload** of the points that list it (newest revision and withdrawal,
//!   signed by their author), so a scanner can fetch the latest state;
//! - accepts **sealed envelopes** about those points only, with a proof of work, size and
//!   count limits, for at most `ENVELOPPE_DUREE_MS`;
//! - hands a recipient its envelopes only on a fresh signed collection proof (`Releve`), so
//!   nobody can list who receives what.
//!
//! It sees recipient keys, point ids, sizes and timing, never the content. Direct messages
//! between real contacts never go through it (CONCEPT.md §5, decision 3).
//!
//! The phone finds a mailbox's network address from its URL through an announcement
//! (`AnnonceBoite`, served by the relay's operator at `<url>/.well-known/tilo-boite.json`);
//! the core parses it, the app fetches it.

use std::collections::BTreeMap;

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::identite::contexte;
use crate::limites::*;
use crate::points::{url_publique_valide, IdPoint};
use crate::points_compte::EtatPoint;
use crate::{CleAuteur, Compte, Enveloppe, Erreur, Identite, Resultat};

/// Path of the announcement on the mailbox's web host.
pub const CHEMIN_ANNONCE: &str = "/.well-known/tilo-boite.json";
const PREFIXE_ADRESSE: &str = "boite:";

fn refus(texte: &str) -> Erreur {
    Erreur::Refus(texte.to_string())
}

/// Signed part of a collection proof: "I, `pour`, collect my envelopes at `boite`, now".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuReleve {
    pub pour: CleAuteur,
    pub boite: String,
    pub horodatage: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Releve {
    pub contenu: ContenuReleve,
    pub signature: Signature,
}

impl Releve {
    pub fn signer(identite: &Identite, boite: &str, maintenant: u64) -> Resultat<Self> {
        let contenu = ContenuReleve {
            pour: identite.cle_publique(),
            boite: boite.to_string(),
            horodatage: maintenant,
        };
        let signature = identite.signer_avec_contexte(contexte::BOITE, &contenu)?;
        Ok(Releve { contenu, signature })
    }
}

/// A request to a mailbox.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum DemandeBoite {
    /// The author's points that list this mailbox (newest revision, withdrawal).
    Publier(Vec<EtatPoint>),
    /// Sealed envelopes about points this mailbox serves.
    Deposer(Vec<Enveloppe>),
    /// My envelopes, on a fresh signed proof.
    Relever(Releve),
    /// The public state of a point (anyone).
    Lire(IdPoint),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum ReponseBoite {
    Acceptes(usize),
    Enveloppes(Vec<Enveloppe>),
    Etat(Option<EtatPoint>),
    Refus(String),
}

/// The state of a community mailbox (persisted by the node as one postcard blob).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Boite {
    /// The URL points list (`ContenuPoint::boites`).
    pub url: String,
    /// Proof of work required on deposits.
    pub travail_bits: u32,
    points: BTreeMap<IdPoint, EtatPoint>,
    enveloppes: Vec<Enveloppe>,
}

impl Boite {
    pub fn nouvelle(url: &str, travail_bits: u32) -> Resultat<Self> {
        if !url_publique_valide(url) {
            return Err(refus("adresse de boîte invalide : https sur un nom de domaine"));
        }
        Ok(Boite {
            url: url.to_string(),
            travail_bits,
            points: BTreeMap::new(),
            enveloppes: Vec::new(),
        })
    }

    pub fn nombre_points(&self) -> usize {
        self.points.len()
    }

    pub fn nombre_enveloppes(&self) -> usize {
        self.enveloppes.len()
    }

    /// Answers one request (all the rules are here; the node only transports).
    pub fn traiter(&mut self, demande: DemandeBoite, maintenant: u64) -> ReponseBoite {
        let r = match demande {
            DemandeBoite::Publier(etats) => self.publier(etats, maintenant).map(ReponseBoite::Acceptes),
            DemandeBoite::Deposer(enveloppes) => self.deposer(enveloppes, maintenant).map(ReponseBoite::Acceptes),
            DemandeBoite::Relever(releve) => self.relever(&releve, maintenant).map(ReponseBoite::Enveloppes),
            DemandeBoite::Lire(id) => Ok(ReponseBoite::Etat(self.lire(&id, maintenant))),
        };
        r.unwrap_or_else(|e| ReponseBoite::Refus(e.to_string()))
    }

    /// Keeps the public state of points that list this mailbox. Returns how many changed.
    pub fn publier(&mut self, etats: Vec<EtatPoint>, maintenant: u64) -> Resultat<usize> {
        if etats.len() > BOITE_POINTS_PAR_AUTEUR {
            return Err(refus("trop de points à la fois"));
        }
        self.purger(maintenant);
        let mut changes = 0;
        for etat in etats {
            let point = &etat.partage.point;
            if point.verifier().is_err() || point.expire(maintenant) || !point.contenu.boites.contains(&self.url) {
                continue;
            }
            if let Some(r) = &etat.retrait {
                if r.verifier().is_err() || r.contenu.auteur != point.contenu.auteur || r.contenu.point != point.id() {
                    continue;
                }
            }
            let id = point.id();
            let auteur = point.contenu.auteur;
            match self.points.get(&id) {
                Some(ancien) => {
                    let a = &ancien.partage.point.contenu;
                    let plus_recent = point.contenu.revision > a.revision
                        || (point.contenu.revision == a.revision && etat.retrait.is_some() && ancien.retrait.is_none());
                    if !plus_recent || a.auteur != auteur || a.cree_le != point.contenu.cree_le {
                        continue;
                    }
                }
                None => {
                    let siens = self
                        .points
                        .values()
                        .filter(|e| e.partage.point.contenu.auteur == auteur)
                        .count();
                    if siens >= BOITE_POINTS_PAR_AUTEUR || self.points.len() >= BOITE_POINTS_MAX {
                        continue;
                    }
                }
            }
            self.points.insert(id, etat);
            changes += 1;
        }
        Ok(changes)
    }

    pub fn lire(&self, id: &IdPoint, maintenant: u64) -> Option<EtatPoint> {
        self.points
            .get(id)
            .filter(|e| !e.partage.point.expire(maintenant))
            .cloned()
    }

    /// Takes envelopes about the points served here: proof of work, size, expiry, per point
    /// and total caps, no duplicates. Returns how many were kept.
    pub fn deposer(&mut self, enveloppes: Vec<Enveloppe>, maintenant: u64) -> Resultat<usize> {
        if enveloppes.len() > SYNCHRO_ENVELOPPES_MAX {
            return Err(refus("trop d'enveloppes à la fois"));
        }
        self.purger(maintenant);
        let mut pris = 0;
        for e in enveloppes {
            if e.verifier_forme(maintenant).is_err() || !e.travail_valide(self.travail_bits) {
                continue;
            }
            let Some(etat) = self.points.get(&e.point) else { continue };
            if etat.partage.point.expire(maintenant) {
                continue;
            }
            let empreinte = e.empreinte();
            if self.enveloppes.iter().any(|x| x.empreinte() == empreinte) {
                continue;
            }
            let du_point = self.enveloppes.iter().filter(|x| x.point == e.point).count();
            if du_point >= BOITE_ENVELOPPES_PAR_POINT || self.enveloppes.len() >= BOITE_ENVELOPPES_MAX {
                continue;
            }
            self.enveloppes.push(e);
            pris += 1;
        }
        Ok(pris)
    }

    /// The envelopes for the key that signed `releve` (fresh, for this mailbox).
    pub fn relever(&self, releve: &Releve, maintenant: u64) -> Resultat<Vec<Enveloppe>> {
        let c = &releve.contenu;
        if c.boite != self.url || maintenant.abs_diff(c.horodatage) > BOITE_PREUVE_VALIDITE_MS {
            return Err(refus("preuve de relève expirée ou pour une autre boîte"));
        }
        c.pour
            .verifier_avec_contexte(contexte::BOITE, c, &releve.signature)
            .map_err(|_| refus("preuve de relève invalide"))?;
        Ok(self
            .enveloppes
            .iter()
            .filter(|e| e.pour == c.pour && e.expire_le > maintenant)
            .take(BOITE_RELEVE_MAX)
            .cloned()
            .collect())
    }

    /// Drops expired envelopes and points.
    pub fn purger(&mut self, maintenant: u64) {
        self.enveloppes.retain(|e| e.expire_le > maintenant);
        self.points.retain(|_, e| !e.partage.point.expire(maintenant));
    }
}

/// What a mailbox's operator publishes at `<url>/.well-known/tilo-boite.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnonceBoite {
    pub url: String,
    /// Network address of the relay (opaque to the core, encoded by the transport).
    pub adresse: String,
}

impl AnnonceBoite {
    pub fn json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Parses an announcement fetched from `url` (it must name that URL).
    pub fn lire(json: &str, url: &str) -> Resultat<Self> {
        if json.len() > INSTITUTION_JSON_MAX_OCTETS {
            return Err(refus("annonce trop longue"));
        }
        let annonce: AnnonceBoite = serde_json::from_str(json).map_err(|_| refus("annonce illisible"))?;
        if annonce.url != url || annonce.adresse.trim().is_empty() || annonce.adresse.len() > 2_048 {
            return Err(refus("annonce pour une autre boîte"));
        }
        Ok(annonce)
    }
}

impl Compte {
    /// Remembers (or forgets) the network address of a mailbox URL.
    pub fn definir_boite(&mut self, url: &str, adresse: Option<&str>) -> Resultat<()> {
        if !url_publique_valide(url) {
            return Err(refus("adresse de boîte invalide"));
        }
        self.depot
            .definir_reglage(&format!("{PREFIXE_ADRESSE}{url}"), adresse.map(|a| a.as_bytes()))
    }

    pub fn adresse_boite(&self, url: &str) -> Resultat<Option<String>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_ADRESSE}{url}"))?
            .and_then(|b| String::from_utf8(b).ok()))
    }

    /// Mailboxes to visit during a sync round: those of my live points, of the points of my
    /// passage contacts, and of the points my waiting envelopes are about.
    pub fn boites_a_visiter(&self) -> Resultat<Vec<String>> {
        let maintenant = crate::maintenant_ms();
        let mut urls: Vec<String> = Vec::new();
        let mut ajouter = |boites: &[String]| {
            for b in boites {
                if !urls.contains(b) {
                    urls.push(b.clone());
                }
            }
        };
        for p in self.mes_points()? {
            if !p.point().expire(maintenant) {
                ajouter(&p.point().contenu.boites);
            }
        }
        let mut ids: Vec<IdPoint> = self.passages()?.iter().map(|p| p.point).collect();
        ids.extend(self.enveloppes_sortantes()?.iter().map(|e| e.point));
        for id in ids {
            if let Some(c) = self.point(&id)? {
                ajouter(&c.point().contenu.boites);
            }
        }
        Ok(urls)
    }

    /// The public state of my live points that list this mailbox.
    pub fn points_pour_boite(&self, url: &str) -> Resultat<Vec<EtatPoint>> {
        let maintenant = crate::maintenant_ms();
        Ok(self
            .mes_points()?
            .into_iter()
            .filter(|p| !p.point().expire(maintenant) && p.point().contenu.boites.iter().any(|b| b == url))
            .map(|p| EtatPoint {
                partage: p.partage,
                retrait: p.retrait,
            })
            .take(BOITE_POINTS_PAR_AUTEUR)
            .collect())
    }

    /// My waiting envelopes about points that list this mailbox (with their proof of work).
    pub fn enveloppes_pour_boite(&self, url: &str) -> Resultat<Vec<Enveloppe>> {
        let mut sortie = Vec::new();
        for e in self.enveloppes_sortantes()? {
            let listee = self
                .point(&e.point)?
                .is_some_and(|c| c.point().contenu.boites.iter().any(|b| b == url));
            if listee && e.travail_valide(ENVELOPPE_TRAVAIL_BITS) {
                sortie.push(e);
            }
        }
        sortie.truncate(SYNCHRO_ENVELOPPES_MAX);
        Ok(sortie)
    }

    /// A fresh collection proof for this mailbox.
    pub fn releve(&self, url: &str) -> Resultat<Releve> {
        Releve::signer(&self.identite, url, crate::maintenant_ms())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horloge::regler_heure_simulee;
    use crate::points::{BrouillonPoint, GenrePoint, MotifRetrait};
    use crate::{maintenant_ms, StockageMemoire};

    const DEBUT: u64 = 1_803_884_400_000;
    const URL: &str = "https://boite.tilleul-bourg.ch";

    fn compte(nom: &str, points: i64) -> Compte {
        let mut c = Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap();
        c.regler_points_simulation(points).unwrap();
        c
    }

    fn annonce(vendeuse: &mut Compte, boites: Vec<String>) -> crate::PointPartage {
        let mut b = BrouillonPoint::nouveau(
            "Table en chêne",
            "À donner.",
            GenrePoint::Annonce {
                prix_centimes: None,
                don: true,
                pret: false,
            },
        );
        b.boites = boites;
        vendeuse.creer_point(b).unwrap()
    }

    #[test]
    fn boite_aller_retour_entre_vendeuse_et_acheteur() {
        regler_heure_simulee(Some(DEBUT));
        let mut boite = Boite::nouvelle(URL, 8).unwrap();
        let mut vendeuse = compte("Vendeuse", 30);
        let mut acheteur = compte("Acheteur", 0);
        let partage = annonce(&mut vendeuse, vec![URL.into()]);
        let id = partage.point.id();
        assert_eq!(vendeuse.boites_a_visiter().unwrap(), vec![URL.to_string()]);
        // The seller publishes the point; anyone can read it back.
        let etats = vendeuse.points_pour_boite(URL).unwrap();
        assert!(matches!(boite.traiter(DemandeBoite::Publier(etats), maintenant_ms()), ReponseBoite::Acceptes(1)));
        assert!(boite.lire(&id, maintenant_ms()).is_some());
        // The buyer scans, writes, deposits.
        acheteur.integrer_point(partage).unwrap();
        acheteur.contacter_point(&id, "Je peux venir la chercher ?").unwrap();
        let a_deposer = acheteur.enveloppes_pour_boite(URL).unwrap();
        assert_eq!(a_deposer.len(), 1);
        assert_eq!(boite.deposer(a_deposer.clone(), maintenant_ms()).unwrap(), 1);
        assert_eq!(boite.deposer(a_deposer, maintenant_ms()).unwrap(), 0, "duplicate");
        // Only the recipient collects, with a fresh proof for this mailbox.
        let faux = acheteur.releve(URL).unwrap();
        assert!(boite.relever(&faux, maintenant_ms()).unwrap().is_empty(), "nothing for the buyer yet");
        let mut vole = vendeuse.releve(URL).unwrap();
        vole.contenu.pour = acheteur.cle();
        assert!(boite.relever(&vole, maintenant_ms()).is_err());
        let ancienne = vendeuse.releve(URL).unwrap();
        let ReponseBoite::Enveloppes(recues) = boite.traiter(DemandeBoite::Relever(vendeuse.releve(URL).unwrap()), maintenant_ms()) else {
            panic!()
        };
        assert_eq!(vendeuse.recevoir_enveloppes(recues, None).unwrap().len(), 1);
        // Answer through the same mailbox.
        vendeuse.ecrire_passage(&acheteur.cle(), "Oui, demain matin").unwrap();
        boite.deposer(vendeuse.enveloppes_pour_boite(URL).unwrap(), maintenant_ms()).unwrap();
        let recues = boite.relever(&acheteur.releve(URL).unwrap(), maintenant_ms()).unwrap();
        acheteur.recevoir_enveloppes(recues, None).unwrap();
        assert_eq!(acheteur.conversation_passage(&vendeuse.cle()).unwrap().len(), 2);
        // A collection proof is short-lived.
        regler_heure_simulee(Some(DEBUT + BOITE_PREUVE_VALIDITE_MS + 1));
        assert!(boite.relever(&ancienne, maintenant_ms()).is_err());
        // A withdrawal replaces the published state; everything expires after a week.
        let retrait = vendeuse.retirer_point(&id, MotifRetrait::Vendu).unwrap();
        assert_eq!(boite.publier(vendeuse.points_pour_boite(URL).unwrap(), maintenant_ms()).unwrap(), 1);
        assert_eq!(boite.lire(&id, maintenant_ms()).unwrap().retrait, Some(retrait));
        regler_heure_simulee(Some(DEBUT + ENVELOPPE_DUREE_MS + 1));
        boite.purger(maintenant_ms());
        assert_eq!(boite.nombre_enveloppes(), 0);
        regler_heure_simulee(None);
    }

    #[test]
    fn boite_refuse_sans_travail_ou_hors_de_ses_points() {
        regler_heure_simulee(Some(DEBUT));
        let mut boite = Boite::nouvelle(URL, 16).unwrap();
        let mut vendeuse = compte("Vendeuse", 30);
        let mut acheteur = compte("Acheteur", 0);
        // A point that does not list this mailbox is not served.
        let ailleurs = annonce(&mut vendeuse, vec!["https://autre-boite.ch".into()]);
        assert_eq!(boite.publier(vec![EtatPoint { partage: ailleurs.clone(), retrait: None }], maintenant_ms()).unwrap(), 0);
        let ici = annonce(&mut vendeuse, vec![URL.into()]);
        boite.publier(vendeuse.points_pour_boite(URL).unwrap(), maintenant_ms()).unwrap();
        // Forged state (bad signature) refused.
        let mut faux = ici.clone();
        faux.point.contenu.texte = "Gratuit, tout !".into();
        assert_eq!(boite.publier(vec![EtatPoint { partage: faux, retrait: None }], maintenant_ms()).unwrap(), 0);
        acheteur.integrer_point(ailleurs.clone()).unwrap();
        acheteur.integrer_point(ici.clone()).unwrap();
        acheteur.contacter_point(&ailleurs.point.id(), "Bonjour").unwrap();
        let sans_travail = acheteur.enveloppes_sortantes().unwrap();
        assert_eq!(boite.deposer(sans_travail, maintenant_ms()).unwrap(), 0, "not a point served here");
        // Without enough proof of work: refused.
        let r = crate::Retour::signer(
            acheteur.identite(),
            ici.point.id(),
            vendeuse.cle(),
            crate::GenreRetour::Contact { texte: "Salut".into() },
            maintenant_ms(),
        )
        .unwrap();
        let mut e = Enveloppe::sceller(&r, maintenant_ms()).unwrap();
        while e.travail_valide(16) {
            e.travail += 1;
        }
        assert_eq!(boite.deposer(vec![e.clone()], maintenant_ms()).unwrap(), 0);
        e.prouver_travail(16);
        assert_eq!(boite.deposer(vec![e], maintenant_ms()).unwrap(), 1);
        // Announcement: the address of a mailbox, for its own URL only.
        let a = AnnonceBoite {
            url: URL.into(),
            adresse: "a1.xyz".into(),
        };
        assert_eq!(AnnonceBoite::lire(&a.json(), URL).unwrap(), a);
        assert!(AnnonceBoite::lire(&a.json(), "https://autre-boite.ch").is_err());
        assert!(Boite::nouvelle("http://192.168.1.2:8080", 8).is_err());
        regler_heure_simulee(None);
    }
}
