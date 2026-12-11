//! Médias : exemples allégés (mis en cache) et images prêtes à afficher.

use std::cell::RefCell;
use std::collections::HashMap;

use noyau::{media, Media, Resultat};

use crate::exemples;

thread_local! {
    static PHOTO: RefCell<Option<(usize, Media)>> = const { RefCell::new(None) };
    static GIF: RefCell<Option<(usize, Media)>> = const { RefCell::new(None) };
    static URLS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

fn prepare(
    cache: &'static std::thread::LocalKey<RefCell<Option<(usize, Media)>>>,
    fabriquer: fn() -> Vec<u8>,
) -> Resultat<(usize, Media)> {
    if let Some(deja) = cache.with(|c| c.borrow().clone()) {
        return Ok(deja);
    }
    let brut = fabriquer();
    let resultat = (brut.len(), media::preparer(&brut)?);
    cache.with(|c| *c.borrow_mut() = Some(resultat.clone()));
    Ok(resultat)
}

/// Photo d'exemple : (poids du fichier d'origine, média allégé).
pub fn photo() -> Resultat<(usize, Media)> {
    prepare(&PHOTO, exemples::photo_lac)
}

/// Animation d'exemple : (poids du fichier d'origine, média allégé).
pub fn gif() -> Resultat<(usize, Media)> {
    prepare(&GIF, exemples::gif_feuille)
}

/// URL `data:` d'un média, mise en cache par identifiant.
pub fn url(cle: &str, est_gif: bool, octets: impl FnOnce() -> Option<Vec<u8>>) -> Option<String> {
    if let Some(u) = URLS.with(|u| u.borrow().get(cle).cloned()) {
        return Some(u);
    }
    let donnees = octets()?;
    let mime = if est_gif { "image/gif" } else { "image/jpeg" };
    let url = format!("data:{mime};base64,{}", data_encoding::BASE64.encode(&donnees));
    URLS.with(|u| u.borrow_mut().insert(cle.to_string(), url.clone()));
    Some(url)
}

/// URL `data:` pour un média qui n'est pas encore publié (aperçu avant envoi).
pub fn url_directe(m: &Media) -> String {
    let mime = if m.type_media == noyau::TypeMedia::Gif {
        "image/gif"
    } else {
        "image/jpeg"
    };
    format!("data:{mime};base64,{}", data_encoding::BASE64.encode(&m.donnees))
}

pub fn base64(octets: &[u8]) -> String {
    data_encoding::BASE64.encode(octets)
}
