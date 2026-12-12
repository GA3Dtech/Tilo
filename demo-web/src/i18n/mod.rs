//! Interface translations for the web demo.
//!
//! French is the reference language and the lookup key (gettext style): write UI text as
//! `t("Texte en français")`, or `tf("{0} contacts", &[&n])` for text with values, and add the
//! entry to the table of the module you are working in (`textes_*.rs`), with the five other
//! languages in the order **it, de, gsw, en, es**. A missing entry falls back to French.
//!
//! Changing language re-renders the whole app (see `App`), so `t()` does not need to be
//! reactive: it simply reads the current language.
//!
//! Static text in `index.html` carries a `data-t` attribute (its French text) and is
//! translated by `traduire_page()`; `data-t-html` is the same with inner HTML.

mod textes_commun;
mod textes_html;
mod textes_lib;
mod textes_nouveaux;
mod textes_ordinateur;
mod textes_points;
mod textes_visite;

use std::cell::{Cell, OnceCell};
use std::collections::HashMap;
use std::fmt::Display;

use noyau::Langue;
use wasm_bindgen::JsCast;

/// One entry: the French text and its translations in it, de, gsw, en, es.
pub type Entree = (&'static str, [&'static str; 5]);

thread_local! {
    static LANGUE: Cell<Langue> = const { Cell::new(Langue::Francais) };
    static TABLE: OnceCell<HashMap<&'static str, &'static [&'static str; 5]>> = const { OnceCell::new() };
}

const CLE_STOCKAGE: &str = "tilo-langue";

fn table<R>(f: impl FnOnce(&HashMap<&'static str, &'static [&'static str; 5]>) -> R) -> R {
    TABLE.with(|t| {
        f(t.get_or_init(|| {
            let mut map = HashMap::new();
            for tableau in [
                textes_commun::TEXTES,
                textes_html::TEXTES,
                textes_lib::TEXTES,
                textes_nouveaux::TEXTES,
                textes_ordinateur::TEXTES,
                textes_points::TEXTES,
                textes_visite::TEXTES,
            ] {
                for (fr, autres) in tableau {
                    map.insert(*fr, autres);
                }
            }
            map
        }))
    })
}

pub fn langue() -> Langue {
    LANGUE.with(|l| l.get())
}

/// Translates a French UI text into the current language.
pub fn t(fr: &'static str) -> &'static str {
    let l = langue();
    if l == Langue::Francais {
        return fr;
    }
    table(|m| m.get(fr).map(|a| a[l.indice() - 1]).filter(|s| !s.is_empty()).unwrap_or(fr))
}

/// Same as `t`, for a text only known at run time (tour steps, core errors…).
pub fn t_dyn(fr: &str) -> String {
    let l = langue();
    if l == Langue::Francais {
        return fr.to_string();
    }
    table(|m| {
        m.get(fr)
            .map(|a| a[l.indice() - 1])
            .filter(|s| !s.is_empty())
            .unwrap_or(fr)
            .to_string()
    })
}

/// Translates a template and replaces `{0}`, `{1}`… with the values.
pub fn tf(fr: &'static str, valeurs: &[&dyn Display]) -> String {
    let mut texte = t(fr).to_string();
    for (i, v) in valeurs.iter().enumerate() {
        texte = texte.replace(&format!("{{{i}}}"), &v.to_string());
    }
    texte
}

/// "1 contact" / "3 contacts", with both forms translated.
/// French uses the singular for 0 and 1; the other five languages only for 1.
pub fn pluriel(n: usize, singulier: &'static str, pluriel: &'static str) -> String {
    let singulier_ok = if langue() == Langue::Francais { n <= 1 } else { n == 1 };
    tf(if singulier_ok { singulier } else { pluriel }, &[&n])
}

fn stockage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Language at start-up: the saved choice, else the browser's, else French.
pub fn langue_initiale() -> Langue {
    let sauvee = stockage()
        .and_then(|s| s.get_item(CLE_STOCKAGE).ok().flatten())
        .and_then(|c| Langue::depuis_code(&c));
    let navigateur = || {
        web_sys::window()
            .and_then(|w| w.navigator().language())
            .and_then(|c| Langue::depuis_code(&c))
    };
    sauvee.or_else(navigateur).unwrap_or_default()
}

/// Sets the interface language, remembers it and translates the static page.
pub fn definir_langue(l: Langue) {
    LANGUE.with(|c| c.set(l));
    if let Some(s) = stockage() {
        let _ = s.set_item(CLE_STOCKAGE, l.code());
    }
    traduire_page();
}

/// Translates the static parts of index.html (`data-t`, `data-t-html`) and `<html lang>`.
pub fn traduire_page() {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if let Some(html) = document.document_element() {
        let _ = html.set_attribute("lang", langue().code());
    }
    for (attribut, html) in [("data-t", false), ("data-t-html", true)] {
        let Ok(liste) = document.query_selector_all(&format!("[{attribut}]")) else {
            continue;
        };
        for i in 0..liste.length() {
            let Some(el) = liste.item(i).and_then(|n| n.dyn_into::<web_sys::Element>().ok()) else {
                continue;
            };
            let Some(fr) = el.get_attribute(attribut) else {
                continue;
            };
            let texte = t_dyn(&fr);
            if html {
                el.set_inner_html(&texte);
            } else {
                el.set_text_content(Some(&texte));
            }
        }
    }
    if let Some(titre) = document.query_selector("title").ok().flatten() {
        if let Some(fr) = titre.get_attribute("data-t") {
            document.set_title(&t_dyn(&fr));
        }
    }
}
