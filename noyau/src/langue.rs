//! Languages: the six interface languages, the language announced by each publication,
//! and the feed's language filter.
//!
//! The interface language and the default publication language are account settings
//! (`reglage`). The feed filter is a list of languages; an empty list means "all languages".
//! Publications without a language (older versions) are always shown.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Compte, Post, Resultat};

const REGLAGE_LANGUE: &str = "langue";
const REGLAGE_FILTRE: &str = "langues_fil";

/// The six languages of Tilo. French is the reference language of the code base.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Langue {
    #[default]
    Francais,
    Italien,
    Allemand,
    /// Swiss German (Schwiizerdütsch), the "local dialect".
    SuisseAllemand,
    Anglais,
    Espagnol,
}

impl Langue {
    pub const TOUTES: [Langue; 6] = [
        Langue::Francais,
        Langue::Italien,
        Langue::Allemand,
        Langue::SuisseAllemand,
        Langue::Anglais,
        Langue::Espagnol,
    ];

    /// BCP 47 code (`gsw` for Swiss German).
    pub fn code(self) -> &'static str {
        match self {
            Langue::Francais => "fr",
            Langue::Italien => "it",
            Langue::Allemand => "de",
            Langue::SuisseAllemand => "gsw",
            Langue::Anglais => "en",
            Langue::Espagnol => "es",
        }
    }

    /// The language's own name, as shown in a language picker.
    pub fn nom_natif(self) -> &'static str {
        match self {
            Langue::Francais => "Français",
            Langue::Italien => "Italiano",
            Langue::Allemand => "Deutsch",
            Langue::SuisseAllemand => "Schwiizerdütsch",
            Langue::Anglais => "English",
            Langue::Espagnol => "Español",
        }
    }

    pub fn depuis_code(code: &str) -> Option<Langue> {
        let code = code.trim().to_ascii_lowercase();
        let base = code.split(['-', '_']).next().unwrap_or("");
        match (code.as_str(), base) {
            ("gsw", _) | ("de-ch", _) | ("de_ch", _) => Some(Langue::SuisseAllemand),
            (_, "fr") => Some(Langue::Francais),
            (_, "it") => Some(Langue::Italien),
            (_, "de") => Some(Langue::Allemand),
            (_, "en") => Some(Langue::Anglais),
            (_, "es") => Some(Langue::Espagnol),
            _ => None,
        }
    }

    /// Position in `TOUTES` (handy for translation tables).
    pub fn indice(self) -> usize {
        self as usize
    }
}

impl fmt::Display for Langue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Does the feed filter let this post through? Empty filter = all languages;
/// a post without a language always passes.
pub fn passe_le_filtre(post: &Post, filtre: &[Langue]) -> bool {
    match post.contenu.langue {
        None => true,
        Some(l) => filtre.is_empty() || filtre.contains(&l),
    }
}

impl Compte {
    /// Interface language, also the default language of my publications.
    pub fn langue(&self) -> Resultat<Langue> {
        Ok(self
            .depot
            .reglage(REGLAGE_LANGUE)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    pub fn definir_langue(&mut self, langue: Langue) -> Resultat<()> {
        self.depot
            .definir_reglage(REGLAGE_LANGUE, Some(&postcard::to_stdvec(&langue)?))
    }

    /// Languages shown in the feed; empty = all.
    pub fn filtre_langues(&self) -> Resultat<Vec<Langue>> {
        Ok(self
            .depot
            .reglage(REGLAGE_FILTRE)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    /// Sets the feed's language filter (empty or all six = no filter).
    pub fn definir_filtre_langues(&mut self, langues: &[Langue]) -> Resultat<()> {
        let mut langues: Vec<Langue> = langues.to_vec();
        langues.sort();
        langues.dedup();
        if langues.len() == Langue::TOUTES.len() {
            langues.clear();
        }
        self.depot
            .definir_reglage(REGLAGE_FILTRE, Some(&postcard::to_stdvec(&langues)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_aller_retour() {
        for l in Langue::TOUTES {
            assert_eq!(Langue::depuis_code(l.code()), Some(l));
        }
        assert_eq!(Langue::depuis_code("de-CH"), Some(Langue::SuisseAllemand));
        assert_eq!(Langue::depuis_code("fr-CH"), Some(Langue::Francais));
        assert_eq!(Langue::depuis_code("pt"), None);
    }
}
