//! The signer card (anti fake sticker, security brief P1-4): before any action on a scanned
//! point, the app and the web viewer show who signed it and how I know them.
//!
//! - the **name as signed** and a **three-word fingerprint** derived from the key (also printed
//!   under every QR, in the point's language; a sticker with another key shows other words);
//! - **how I know the signer**: me, contact, verified via a domain, known via a contact (the
//!   signer vouched for one of my contacts), sponsored by one of my contacts, or unknown;
//! - **since when the key is known**: the oldest of the first time this device saw it and the
//!   sponsorships signed by people I know; younger than 30 days → "New account";
//! - **sticker memory**: for lasting places (shop windows, places) the device remembers which
//!   key signed the point of that name in that zone; another key raises a red warning.

use serde::{Deserialize, Serialize};

use crate::institution::VerificationDomaine;
use crate::limites::COMPTE_RECENT_MS;
use crate::mots::MOTS;
use crate::points::{MotifRetrait, PointPartage, TypePoint};
use crate::{maintenant_ms, CleAuteur, Compte, Langue, Resultat};

const PREFIXE_VUE: &str = "cle_vue:";
const PREFIXE_AUTOCOLLANT: &str = "autocollant:";

/// Three bytes of `blake3("tilo/empreinte/1" || key)`: one word each.
pub fn empreinte(cle: &CleAuteur) -> [u8; 3] {
    let mut h = blake3::Hasher::new();
    h.update(b"tilo/empreinte/1");
    h.update(&cle.0);
    let o = h.finalize();
    [o.as_bytes()[0], o.as_bytes()[1], o.as_bytes()[2]]
}

/// The three words of a key's fingerprint, in one language.
pub fn mots_empreinte(cle: &CleAuteur, langue: Langue) -> [&'static str; 3] {
    empreinte(cle).map(|i| MOTS[i as usize][langue.indice()])
}

/// "linde · brunnen · laube".
pub fn texte_empreinte(cle: &CleAuteur, langue: Langue) -> String {
    mots_empreinte(cle, langue).join(" · ")
}

/// How I know the signer of a point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LienSignataire {
    Moi,
    /// One of my contacts.
    Contact,
    /// The key is listed by this domain's `tilo.json` (checked less than 30 days ago).
    VerifieVia(String),
    /// The signer vouched for this contact of mine: they know each other.
    ConnuVia(String),
    /// One of the signer's sponsors is this contact of mine.
    ParraineParConnu(String),
    Inconnu,
}

/// The previous signer of a place's sticker, when another key signs it now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AncienSignataire {
    pub cle: CleAuteur,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CarteSignataire {
    pub cle: CleAuteur,
    /// The name as signed in the point.
    pub nom: String,
    pub lien: LienSignataire,
    /// Names of all the sponsors carried with the point (signatures checked).
    pub parrains: Vec<String>,
    /// Those sponsors who are my contacts.
    pub parrains_connus: Vec<String>,
    pub empreinte: [u8; 3],
    /// Oldest evidence that this key exists, if any (ms).
    pub connu_depuis: Option<u64>,
    /// Key known for less than 30 days: "New account".
    pub compte_recent: bool,
    /// Domain claimed by the point, and its verification if fresh.
    pub domaine: Option<String>,
    pub verification: Option<VerificationDomaine>,
    /// Somebody else signed this place's sticker before.
    pub alerte_autocollant: Option<AncienSignataire>,
    pub type_point: TypePoint,
    pub zone: String,
    pub signe_le: u64,
    pub expire_le: u64,
    pub expire: bool,
    /// Withdrawn by its author (known to this device).
    pub retrait: Option<MotifRetrait>,
    /// This device knows a newer revision than the scanned one.
    pub revision_plus_recente: bool,
}

impl CarteSignataire {
    pub fn mots(&self, langue: Langue) -> [&'static str; 3] {
        self.empreinte.map(|i| MOTS[i as usize][langue.indice()])
    }

    /// Anything the person must see in amber or red before acting.
    pub fn avertissement(&self) -> bool {
        self.compte_recent
            || self.alerte_autocollant.is_some()
            || self.expire
            || self.retrait.is_some()
            || (self.domaine.is_some() && self.verification.is_none())
    }
}

fn normaliser(titre: &str) -> String {
    titre.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn cle_autocollant(p: &PointPartage) -> String {
    let c = &p.point.contenu;
    format!(
        "{PREFIXE_AUTOCOLLANT}{}:{:?}:{}",
        c.zone,
        c.genre.type_point(),
        normaliser(&c.titre)
    )
}

impl Compte {
    /// First time this device saw a key (scanned point), if ever.
    pub fn premiere_vue(&self, cle: &CleAuteur) -> Resultat<Option<u64>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_VUE}{}", cle.hex()))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// Builds the signer card of a scanned point. Pure: nothing is recorded (see `scanner_point`).
    pub fn carte_signataire(&self, partage: &PointPartage) -> Resultat<CarteSignataire> {
        let c = &partage.point.contenu;
        let cle = c.auteur;
        let maintenant = maintenant_ms();
        let contacts = self.contacts()?;
        let nom_contact = |k: &CleAuteur| contacts.iter().find(|x| x.cle == *k).map(|x| x.nom.clone());

        let parrainages: Vec<_> = partage
            .parrainages
            .iter()
            .filter(|p| p.contenu.filleul == cle && p.verifier().is_ok())
            .collect();
        let parrains = parrainages.iter().map(|p| p.contenu.nom_parrain.clone()).collect();
        let parrains_connus: Vec<String> = parrainages
            .iter()
            .filter_map(|p| {
                if p.contenu.parrain == self.cle() {
                    Some(self.identite.nom.clone())
                } else {
                    nom_contact(&p.contenu.parrain)
                }
            })
            .collect();
        // The signer vouched for one of my contacts.
        let connu_via = contacts
            .iter()
            .find(|x| x.parrainages.iter().any(|p| p.contenu.parrain == cle))
            .map(|x| x.nom.clone());
        let verification = match &c.domaine {
            Some(d) => self.verification_domaine(d, &cle)?,
            None => None,
        };

        let lien = if cle == self.cle() {
            LienSignataire::Moi
        } else if nom_contact(&cle).is_some() {
            LienSignataire::Contact
        } else if let Some(v) = &verification {
            LienSignataire::VerifieVia(v.domaine.clone())
        } else if let Some(nom) = connu_via {
            LienSignataire::ConnuVia(nom)
        } else if let Some(nom) = parrains_connus.first() {
            LienSignataire::ParraineParConnu(nom.clone())
        } else {
            LienSignataire::Inconnu
        };

        // Age: first seen here, or sponsorships signed by people I know (a sponsorship from a
        // stranger's key could be backdated by a key farm, so it does not count).
        let mut preuves: Vec<u64> = self.premiere_vue(&cle)?.into_iter().collect();
        preuves.extend(
            parrainages
                .iter()
                .filter(|p| p.contenu.parrain == self.cle() || nom_contact(&p.contenu.parrain).is_some())
                .map(|p| p.contenu.horodatage),
        );
        if let Some(contact) = contacts.iter().find(|x| x.cle == cle) {
            preuves.extend(contact.parrainages.iter().map(|p| p.contenu.horodatage));
        }
        let connu_depuis = preuves.into_iter().min();
        let compte_recent = !matches!(lien, LienSignataire::Moi | LienSignataire::Contact)
            && connu_depuis.is_none_or(|t| maintenant.saturating_sub(t) < COMPTE_RECENT_MS);

        let alerte_autocollant = if c.genre.type_point().est_un_lieu() {
            self.depot
                .reglage(&cle_autocollant(partage))?
                .and_then(|b| postcard::from_bytes::<AncienSignataire>(&b).ok())
                .filter(|a| a.cle != cle)
        } else {
            None
        };

        let connu = self.point(&partage.point.id())?;
        Ok(CarteSignataire {
            cle,
            nom: c.nom_auteur.clone(),
            lien,
            parrains,
            parrains_connus,
            empreinte: empreinte(&cle),
            connu_depuis,
            compte_recent,
            domaine: c.domaine.clone(),
            verification,
            alerte_autocollant,
            type_point: c.genre.type_point(),
            zone: c.zone.clone(),
            signe_le: c.horodatage,
            expire_le: c.expire_le,
            expire: partage.point.expire(maintenant),
            retrait: connu.as_ref().and_then(|k| k.retrait.as_ref().map(|r| r.contenu.motif)),
            revision_plus_recente: connu.is_some_and(|k| k.point().contenu.revision > c.revision),
        })
    }

    /// A point was scanned: decodes and checks it, builds the signer card (from what was known
    /// *before* this scan), then remembers the key and the place's signer and keeps the point.
    /// Following it is a separate, explicit choice (`suivre_point`).
    pub fn scanner_point(&mut self, texte: &str) -> Resultat<(PointPartage, CarteSignataire)> {
        let partage = PointPartage::decoder(texte)?;
        let carte = self.carte_signataire(&partage)?;
        let cle = partage.point.contenu.auteur;
        if self.premiere_vue(&cle)?.is_none() {
            self.depot.definir_reglage(
                &format!("{PREFIXE_VUE}{}", cle.hex()),
                Some(&postcard::to_stdvec(&maintenant_ms())?),
            )?;
        }
        // Only the first signer of a place is remembered: a fake sticker must not overwrite it.
        let memoire = cle_autocollant(&partage);
        if partage.point.type_point().est_un_lieu() && !carte.expire && self.depot.reglage(&memoire)?.is_none() {
            let signataire = AncienSignataire {
                cle,
                nom: partage.point.contenu.nom_auteur.clone(),
            };
            self.depot
                .definir_reglage(&memoire, Some(&postcard::to_stdvec(&signataire)?))?;
        }
        // Too many points from this author, expired… the card is still shown.
        let _ = self.integrer_point(partage.clone());
        Ok((partage, carte))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horloge::regler_heure_simulee;
    use crate::points::{BrouillonPoint, GenrePoint, Point};
    use crate::{Identite, StockageMemoire};

    const DEBUT: u64 = 1_803_884_400_000;
    const JOUR: u64 = 24 * 3600 * 1000;

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap()
    }

    fn rencontre(a: &mut Compte, b: &mut Compte) {
        let ia = a.invitation_brute(None).unwrap();
        let ib = b.invitation_brute(None).unwrap();
        a.ajouter_invitation(&ib).unwrap();
        b.ajouter_invitation(&ia).unwrap();
    }

    fn boulangerie(identite: &Identite) -> PointPartage {
        let p = Point::signer(
            identite,
            1,
            0,
            None,
            BrouillonPoint::nouveau("Boulangerie du Bourg", "", GenrePoint::Vitrine { horaires: None }),
        )
        .unwrap();
        PointPartage::nouveau(p, &[])
    }

    #[test]
    fn empreinte_en_trois_mots() {
        let a = Identite::generer("A", 46.5, 6.6).unwrap().cle_publique();
        let b = Identite::generer("B", 46.5, 6.6).unwrap().cle_publique();
        assert_eq!(
            mots_empreinte(&a, Langue::Allemand),
            mots_empreinte(&a, Langue::Allemand)
        );
        assert_eq!(texte_empreinte(&a, Langue::Francais).split(" · ").count(), 3);
        // Same row in every language.
        let i = empreinte(&a)[0] as usize;
        assert_eq!(
            mots_empreinte(&a, Langue::Anglais)[0],
            MOTS[i][Langue::Anglais.indice()]
        );
        assert_ne!(
            empreinte(&a),
            empreinte(&b),
            "24 bits: a collision here is a 1 in 16 million event"
        );
        for langue in Langue::TOUTES {
            let mut mots: Vec<&str> = MOTS.iter().map(|m| m[langue.indice()]).collect();
            mots.sort();
            mots.dedup();
            assert_eq!(mots.len(), 256, "{langue}: every word unique");
        }
    }

    #[test]
    fn comment_je_connais_le_signataire() {
        let mut moi = compte("Léa");
        let mut marie = compte("Marie");
        rencontre(&mut moi, &mut marie);
        // Marie's sponsor signs a point: "sponsored by Marie" needs Marie to be the sponsor.
        let vendeur = Identite::generer("Victor", 46.52, 6.63).unwrap();
        let parrainage = marie.identite().parrainer(&vendeur.invitation(None, vec![]), &crate::rencontre::rencontre_entre(marie.identite(), &vendeur)).unwrap();
        let p = Point::signer(
            &vendeur,
            1,
            0,
            None,
            BrouillonPoint::nouveau(
                "Vélo",
                "",
                GenrePoint::Annonce {
                    prix_centimes: None,
                    don: true,
                    pret: false,
                },
            ),
        )
        .unwrap();
        let carte = moi
            .carte_signataire(&PointPartage::nouveau(p.clone(), &[parrainage.clone()]))
            .unwrap();
        assert_eq!(carte.lien, LienSignataire::ParraineParConnu("Marie".into()));
        assert_eq!(carte.parrains_connus, vec!["Marie".to_string()]);
        // Without the sponsorship: unknown, and a new account.
        let carte = moi.carte_signataire(&PointPartage::nouveau(p, &[])).unwrap();
        assert_eq!(carte.lien, LienSignataire::Inconnu);
        assert!(carte.compte_recent && carte.avertissement());
        // A contact.
        let mien = moi
            .creer_point(BrouillonPoint::nouveau(
                "Perceuse",
                "",
                GenrePoint::Annonce {
                    prix_centimes: None,
                    don: false,
                    pret: true,
                },
            ))
            .unwrap();
        assert_eq!(marie.carte_signataire(&mien).unwrap().lien, LienSignataire::Contact);
        assert_eq!(moi.carte_signataire(&mien).unwrap().lien, LienSignataire::Moi);
        // Known via Marie: the signer vouched for Marie.
        let mut voisin = compte("Valentin");
        let pour_marie = voisin
            .identite()
            .parrainer(
                &marie.invitation_brute(None).unwrap(),
                &crate::rencontre::rencontre_entre(voisin.identite(), marie.identite()),
            )
            .unwrap();
        marie.recevoir_parrainage(&pour_marie).unwrap();
        let mut moi2 = compte("Léo");
        rencontre(&mut moi2, &mut marie);
        let point_voisin = voisin
            .creer_point(BrouillonPoint::nouveau(
                "Échelle",
                "",
                GenrePoint::Annonce {
                    prix_centimes: None,
                    don: false,
                    pret: true,
                },
            ))
            .unwrap();
        assert_eq!(
            moi2.carte_signataire(&point_voisin).unwrap().lien,
            LienSignataire::ConnuVia("Marie".into())
        );
    }

    #[test]
    fn nouveau_compte_puis_connu() {
        regler_heure_simulee(Some(DEBUT));
        let mut moi = compte("Léa");
        let boulanger = Identite::generer("Boulangerie Dupont", 46.52, 6.63).unwrap();
        let code = boulangerie(&boulanger).encoder().unwrap();
        let (_, carte) = moi.scanner_point(&code).unwrap();
        assert!(carte.compte_recent);
        regler_heure_simulee(Some(DEBUT + 31 * JOUR));
        let (_, carte) = moi.scanner_point(&code).unwrap();
        assert!(!carte.compte_recent, "seen here for more than 30 days");
        assert_eq!(carte.connu_depuis, Some(DEBUT));
        regler_heure_simulee(None);
    }

    #[test]
    fn faux_autocollant_sur_une_vitrine() {
        let mut moi = compte("Léa");
        let vrai = Identite::generer("Boulangerie Dupont", 46.52, 6.63).unwrap();
        let faux = Identite::generer("Boulangerie Dupont", 46.52, 6.63).unwrap();
        let (_, carte) = moi.scanner_point(&boulangerie(&vrai).encoder().unwrap()).unwrap();
        assert_eq!(carte.alerte_autocollant, None);
        let (_, carte) = moi.scanner_point(&boulangerie(&faux).encoder().unwrap()).unwrap();
        let alerte = carte.alerte_autocollant.clone().expect("another key signed this shop before");
        assert_eq!(alerte.cle, vrai.cle_publique());
        assert_ne!(
            carte.mots(Langue::Francais),
            mots_empreinte(&vrai.cle_publique(), Langue::Francais)
        );
        // The fake did not replace the memory: the real shop still shows no warning.
        let (_, carte) = moi.scanner_point(&boulangerie(&vrai).encoder().unwrap()).unwrap();
        assert_eq!(carte.alerte_autocollant, None);
    }

    #[test]
    fn verifie_via_un_domaine() {
        let commune = Identite::depuis_octets(&[7u8; 32], "Commune de X".into(), "u0k8g".into());
        let mut b = BrouillonPoint::nouveau(
            "Pilier public",
            "",
            GenrePoint::Lieu {
                lieu: crate::points::GenreLieu::Pilier,
                ferme: false,
            },
        );
        b.domaine = Some("commune-x.ch".into());
        let partage = PointPartage::nouveau(Point::signer(&commune, 1, 0, None, b).unwrap(), &[]);
        let mut moi = compte("Léa");
        let carte = moi.carte_signataire(&partage).unwrap();
        assert!(carte.verification.is_none() && carte.avertissement());
        moi.enregistrer_verification(
            "commune-x.ch",
            &commune.cle_publique(),
            include_str!("../tests/fixtures/tilo.json"),
        )
        .unwrap();
        let carte = moi.carte_signataire(&partage).unwrap();
        assert_eq!(carte.lien, LienSignataire::VerifieVia("commune-x.ch".into()));
    }
}
