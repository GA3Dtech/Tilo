//! Institutional accounts verifiable without a central server (`docs/design/points-tilo.md` §9).
//!
//! A commune, school, association or hut lists its keys in a static file on its own website:
//!
//! ```text
//! GET https://commune-x.ch/.well-known/tilo.json
//! { "tilo": 1, "nom": "Commune de X",
//!   "cles": [ { "cle": "<64 hex>", "role": "communication", "depuis": "2027-01-10" } ],
//!   "revoquees": ["<64 hex>"] }
//! ```
//!
//! The core stays network free: the app or the viewer does the HTTPS fetch (TLS required, no
//! redirect to another domain) and hands the body to `verifier`. A positive result is cached
//! `INSTITUTION_VERIFICATION_MS` (30 days) and re-checked when online; a failed check drops
//! the badge at once (revocation).
//!
//! What it proves: "whoever controls this website lists this key". Lookalike domains remain
//! the residual risk; the interfaces show the domain in large type.

use serde::{Deserialize, Serialize};

use crate::limites::{INSTITUTION_JSON_MAX_OCTETS, INSTITUTION_VERIFICATION_MS};
use crate::points::domaine_valide;
use crate::{maintenant_ms, CleAuteur, Compte, Erreur, Resultat};

const REGLAGE_MOI: &str = "institution_moi";
const PREFIXE_CACHE: &str = "institution:";

#[derive(Deserialize)]
struct Fichier {
    tilo: u32,
    nom: String,
    cles: Vec<CleFichier>,
    #[serde(default)]
    revoquees: Vec<String>,
}

#[derive(Deserialize)]
struct CleFichier {
    cle: String,
    #[serde(default)]
    role: String,
}

/// A successful check: this key is listed by this domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationDomaine {
    pub domaine: String,
    pub cle: CleAuteur,
    /// Name the institution gives itself in its file.
    pub nom: String,
    pub role: String,
    pub verifie_le: u64,
}

impl VerificationDomaine {
    pub fn a_jour(&self, maintenant: u64) -> bool {
        maintenant.saturating_sub(self.verifie_le) < INSTITUTION_VERIFICATION_MS
    }
}

/// Where to fetch the keys of a domain.
pub fn url_tilo_json(domaine: &str) -> Resultat<String> {
    if !domaine_valide(domaine) {
        return Err(Erreur::Refus("domaine invalide".into()));
    }
    Ok(format!("https://{domaine}/.well-known/tilo.json"))
}

/// Checks that the `tilo.json` served by `domaine` lists `cle` and does not revoke it.
pub fn verifier(json: &str, domaine: &str, cle: &CleAuteur) -> Resultat<VerificationDomaine> {
    let refus = |t: &str| Erreur::Refus(t.to_string());
    if !domaine_valide(domaine) {
        return Err(refus("domaine invalide"));
    }
    if json.len() > INSTITUTION_JSON_MAX_OCTETS {
        return Err(refus("tilo.json trop volumineux"));
    }
    let fichier: Fichier = serde_json::from_str(json).map_err(|_| refus("tilo.json illisible"))?;
    if fichier.tilo != 1 {
        return Err(refus("version de tilo.json inconnue"));
    }
    let hex = cle.hex();
    if fichier.revoquees.iter().any(|r| r.trim().eq_ignore_ascii_case(&hex)) {
        return Err(refus("clé révoquée par le domaine"));
    }
    let listee = fichier
        .cles
        .iter()
        .find(|c| c.cle.trim().eq_ignore_ascii_case(&hex))
        .ok_or_else(|| refus("clé absente de tilo.json"))?;
    let nom: String = fichier.nom.trim().chars().take(80).collect();
    Ok(VerificationDomaine {
        domaine: domaine.to_string(),
        cle: *cle,
        nom,
        role: listee.role.trim().chars().take(40).collect(),
        verifie_le: maintenant_ms(),
    })
}

fn cle_cache(domaine: &str, cle: &CleAuteur) -> String {
    format!("{PREFIXE_CACHE}{domaine}:{}", cle.hex())
}

impl Compte {
    /// Records the result of fetching `https://<domaine>/.well-known/tilo.json` for a key.
    /// A failed check (key gone or revoked) forgets any previous verification at once.
    pub fn enregistrer_verification(
        &mut self,
        domaine: &str,
        cle: &CleAuteur,
        json: &str,
    ) -> Resultat<VerificationDomaine> {
        match verifier(json, domaine, cle) {
            Ok(v) => {
                self.depot
                    .definir_reglage(&cle_cache(domaine, cle), Some(&postcard::to_stdvec(&v)?))?;
                Ok(v)
            }
            Err(e) => {
                self.depot.definir_reglage(&cle_cache(domaine, cle), None)?;
                Err(e)
            }
        }
    }

    /// A verification of this key by this domain, if done less than 30 days ago.
    pub fn verification_domaine(&self, domaine: &str, cle: &CleAuteur) -> Resultat<Option<VerificationDomaine>> {
        let v: Option<VerificationDomaine> = self
            .depot
            .reglage(&cle_cache(domaine, cle))?
            .and_then(|b| postcard::from_bytes(&b).ok());
        Ok(v.filter(|v| v.a_jour(maintenant_ms())))
    }

    /// Declares this account as an institution: its own key must be listed by the domain.
    /// Institutions skip the score gate for places and questions, with their own quotas.
    pub fn declarer_institution(&mut self, domaine: &str, json: &str) -> Resultat<VerificationDomaine> {
        let cle = self.cle();
        let v = self.enregistrer_verification(domaine, &cle, json)?;
        self.depot.definir_reglage(REGLAGE_MOI, Some(domaine.as_bytes()))?;
        Ok(v)
    }

    /// My verified institution domain, if the verification is still fresh.
    pub fn mon_institution(&self) -> Resultat<Option<String>> {
        let Some(octets) = self.depot.reglage(REGLAGE_MOI)? else {
            return Ok(None);
        };
        let domaine = String::from_utf8_lossy(&octets).to_string();
        Ok(self.verification_domaine(&domaine, &self.cle())?.map(|_| domaine))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horloge::regler_heure_simulee;
    use crate::{Identite, StockageMemoire};

    /// Public key of the fixture identity (secret = 32 × 7).
    fn commune() -> Identite {
        Identite::depuis_octets(&[7u8; 32], "Commune de X".into(), "u0k8g".into())
    }

    const FIXTURE: &str = include_str!("../tests/fixtures/tilo.json");
    const FIXTURE_REVOQUEE: &str = include_str!("../tests/fixtures/tilo-revoquee.json");

    #[test]
    fn cle_listee_par_le_domaine() {
        let cle = commune().cle_publique();
        let v = verifier(FIXTURE, "commune-x.ch", &cle).unwrap();
        assert_eq!(v.nom, "Commune de X");
        assert_eq!(v.role, "communication");
        let autre = Identite::generer("Faux", 46.5, 6.6).unwrap().cle_publique();
        assert!(verifier(FIXTURE, "commune-x.ch", &autre).is_err());
        assert!(verifier(FIXTURE_REVOQUEE, "commune-x.ch", &cle).is_err());
        assert!(verifier("{pas du json", "commune-x.ch", &cle).is_err());
        assert!(verifier(FIXTURE, "10.0.0.1", &cle).is_err());
        assert!(verifier(&FIXTURE.replace("\"tilo\": 1", "\"tilo\": 2"), "commune-x.ch", &cle).is_err());
        assert_eq!(
            url_tilo_json("commune-x.ch").unwrap(),
            "https://commune-x.ch/.well-known/tilo.json"
        );
    }

    #[test]
    fn cache_trente_jours_et_revocation() {
        let mut compte = Compte::avec_identite(Box::new(StockageMemoire::nouveau()), commune()).unwrap();
        let debut = 1_803_884_400_000;
        regler_heure_simulee(Some(debut));
        compte.declarer_institution("commune-x.ch", FIXTURE).unwrap();
        assert_eq!(compte.mon_institution().unwrap().as_deref(), Some("commune-x.ch"));
        regler_heure_simulee(Some(debut + INSTITUTION_VERIFICATION_MS + 1));
        assert_eq!(
            compte.mon_institution().unwrap(),
            None,
            "must be re-checked after 30 days"
        );
        compte.declarer_institution("commune-x.ch", FIXTURE).unwrap();
        assert!(compte.mon_institution().unwrap().is_some());
        // Revoked: the badge goes at once.
        let cle = compte.cle();
        assert!(compte
            .enregistrer_verification("commune-x.ch", &cle, FIXTURE_REVOQUEE)
            .is_err());
        assert_eq!(compte.mon_institution().unwrap(), None);
        regler_heure_simulee(None);
    }
}
