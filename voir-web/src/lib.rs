//! Static web viewer for Tilo points ("view without installing", `docs/design/points-tilo.md`
//! §12). The page reads `location.hash`, hands it to `lire_point`, and renders the JSON it gets
//! back. Everything happens in the browser: the fragment is never sent to any server. The only
//! optional request is the `.well-known/tilo.json` check of a claimed domain, made by the page
//! when the person asks for it, and checked here by `verifier_domaine`.
//!
//! Not in the viewer: voting, contacting, replying. Acting needs a key, so it needs the app.

use noyau::carte::mots_empreinte;
use noyau::points::{GenreLieu, GenrePoint, QuoiRecherche};
use noyau::{CleAuteur, Langue, PointPartage};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

fn genre_json(genre: &GenrePoint) -> Value {
    match genre {
        GenrePoint::Annonce {
            prix_centimes,
            don,
            pret,
        } => json!({ "type": "annonce", "prix_centimes": prix_centimes, "don": don, "pret": pret }),
        GenrePoint::Recherche { quoi, perdu } => json!({
            "type": "recherche",
            "animal": *quoi == QuoiRecherche::Animal,
            "perdu": perdu,
        }),
        GenrePoint::Vitrine { horaires } => json!({ "type": "vitrine", "horaires": horaires }),
        GenrePoint::Lieu { lieu, ferme } => json!({
            "type": "lieu",
            "lieu": match lieu {
                GenreLieu::Immeuble => "immeuble",
                GenreLieu::Sentier => "sentier",
                GenreLieu::Cabane => "cabane",
                GenreLieu::BoiteALivres => "boite_a_livres",
                GenreLieu::Pilier => "pilier",
                GenreLieu::Evenement => "evenement",
                GenreLieu::Club => "club",
                GenreLieu::Autre => "autre",
            },
            "ferme": ferme,
        }),
        GenrePoint::Question { options, cloture } => json!({ "type": "question", "options": options, "cloture": cloture }),
        GenrePoint::Article { taille_corps, .. } => json!({ "type": "article", "taille_corps": taille_corps }),
    }
}

/// Decodes and checks a scanned point (`texte`: the whole URL or its fragment) at time
/// `maintenant` (ms, from the browser clock). `langue`: the reader's language code.
/// Returns JSON: `{ "ok": true, "point": {…}, "signataire": {…} }` or `{ "ok": false, "erreur": "…" }`.
pub fn lire_point_a(texte: &str, langue: &str, maintenant: u64) -> String {
    noyau::regler_heure_simulee(Some(maintenant));
    let partage = match PointPartage::decoder(texte) {
        Ok(p) => p,
        Err(e) => return json!({ "ok": false, "erreur": e.to_string() }).to_string(),
    };
    let lecteur = Langue::depuis_code(langue).unwrap_or_default();
    let c = &partage.point.contenu;
    let parrains: Vec<Value> = partage
        .parrainages
        .iter()
        .map(|p| json!({ "nom": p.contenu.nom_parrain, "le": p.contenu.horodatage }))
        .collect();
    json!({
        "ok": true,
        "point": {
            "id": partage.point.id().hex(),
            "titre": c.titre,
            "texte": c.texte,
            "genre": genre_json(&c.genre),
            "zone": c.zone,
            "langue": c.langue.code(),
            "revision": c.revision,
            "signe_le": c.horodatage,
            "cree_le": c.cree_le,
            "expire_le": c.expire_le,
            "expire": partage.point.expire(maintenant),
            "domaine": c.domaine,
            "miroir": c.miroir,
            "photo": c.media.is_some(),
        },
        "signataire": {
            "nom": c.nom_auteur,
            "cle": c.auteur.hex(),
            "mots": mots_empreinte(&c.auteur, lecteur),
            "mots_affiche": mots_empreinte(&c.auteur, c.langue),
            "parrains": parrains,
        },
    })
    .to_string()
}

#[wasm_bindgen]
pub fn lire_point(texte: &str, langue: &str) -> String {
    lire_point_a(texte, langue, js_sys::Date::now() as u64)
}

/// Checks a domain's `tilo.json` (fetched by the page) against the signer's key.
#[wasm_bindgen]
pub fn verifier_domaine(json_tilo: &str, domaine: &str, cle_hex: &str) -> String {
    let Some(cle) = CleAuteur::depuis_hex(cle_hex) else {
        return json!({ "ok": false, "erreur": "clé invalide" }).to_string();
    };
    match noyau::institution::verifier(json_tilo, domaine, &cle) {
        Ok(v) => json!({ "ok": true, "nom": v.nom, "role": v.role }).to_string(),
        Err(e) => json!({ "ok": false, "erreur": e.to_string() }).to_string(),
    }
}

/// Where the page fetches a domain's keys.
#[wasm_bindgen]
pub fn url_tilo_json(domaine: &str) -> String {
    noyau::institution::url_tilo_json(domaine).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use noyau::points::{BrouillonPoint, Point};
    use noyau::Identite;

    #[test]
    fn lit_un_point_depuis_le_fragment() {
        let a = Identite::generer("Alice", 46.52, 6.63).unwrap();
        let p = Point::signer(
            &a,
            1,
            0,
            None,
            BrouillonPoint::nouveau(
                "Vélo",
                "80 francs",
                GenrePoint::Annonce {
                    prix_centimes: Some(8_000),
                    don: false,
                    pret: false,
                },
            ),
        )
        .unwrap();
        let url = PointPartage::nouveau(p.clone(), &[]).url("https://exemple.ch/p/").unwrap();
        let v: Value = serde_json::from_str(&lire_point_a(&url, "de", p.contenu.horodatage)).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["point"]["titre"], "Vélo");
        assert_eq!(v["point"]["genre"]["prix_centimes"], 8000);
        assert_eq!(v["signataire"]["mots"].as_array().unwrap().len(), 3);
        let v: Value = serde_json::from_str(&lire_point_a("https://exemple.ch/p/#inv1abc", "fr", 0)).unwrap();
        assert_eq!(v["ok"], false);
        let v: Value =
            serde_json::from_str(&lire_point_a(&url, "fr", p.contenu.expire_le + 1)).unwrap();
        assert_eq!(v["point"]["expire"], true);
        noyau::regler_heure_simulee(None);
    }
}
