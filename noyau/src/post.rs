//! Posts: short text (500 characters), optional lightweight media, signed by the author.
//!
//! - A **relay** (`relais`) is a post signed by the person who relays and containing the
//!   original post, signature included: the chain cannot be forged.
//! - An **edit** is a new post that replaces another (`remplace`).
//! - The **manifest** (`manifeste`) tells each contact which posts they are allowed to see now:
//!   anything no longer listed disappears on their side.

use std::fmt;

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::limites::{
    ARTICLE_MAX_CARACTERES, DUREE_VIE_ARTICLE_MS, DUREE_VIE_MS, NIVEAUX, POINT_RAYON_MAX_KM, RELAIS_MAX,
    TEXTE_MAX_CARACTERES,
    TITRE_MAX_CARACTERES, VITRINE_MAX, VOTATION_DUREE_MAX_MS, VOTATION_DUREE_MIN_MS, VOTATION_OPTIONS_MAX,
    VOTATION_OPTION_MAX_CARACTERES, VOTATION_QUESTION_MAX_CARACTERES,
};
use crate::identite::contexte;
use crate::points::IdPoint;
use crate::{maintenant_ms, CleAuteur, Erreur, Identite, Langue, Media, Resultat};

/// The groups in which contacts are filed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Groupe {
    Famille,
    Pro,
    Voisins,
    Connaissances,
}

impl Groupe {
    pub const TOUS: [Groupe; 4] = [Groupe::Famille, Groupe::Pro, Groupe::Voisins, Groupe::Connaissances];

    pub fn nom(&self) -> &'static str {
        match self {
            Groupe::Famille => "Famille",
            Groupe::Pro => "Pro",
            Groupe::Voisins => "Voisins",
            Groupe::Connaissances => "Connaissances",
        }
    }
}

impl fmt::Display for Groupe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.nom())
    }
}

/// A group up to a level: level 1 = the closest, 2 includes 1, 3 includes 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cercle {
    pub groupe: Groupe,
    pub niveau: u8,
}

/// Who a post is addressed to: circles (group and level), and/or the contacts
/// within `rayon_km`. Nothing chosen = all my contacts.
/// `sujets`: additionally published on these topics, visible to those who follow them,
/// even if they do not know me (a voluntary choice on both sides).
/// `points`: additionally published in the channel of this Tilo point (at most one), visible
/// to those who follow it (see `points_compte.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audience {
    pub cercles: Vec<Cercle>,
    pub rayon_km: Option<u16>,
    pub sujets: Vec<String>,
    pub points: Vec<IdPoint>,
}

impl Audience {
    pub fn tous() -> Self {
        Audience::default()
    }

    pub fn rayon(km: u16) -> Self {
        Audience {
            rayon_km: Some(km),
            ..Default::default()
        }
    }

    /// All my contacts, and also published on these topics.
    pub fn sujets(sujets: &[&str]) -> Self {
        Audience {
            sujets: sujets.iter().map(|s| normaliser_sujet(s)).collect(),
            ..Default::default()
        }
    }

    /// All my contacts, and also in the channel of this point.
    pub fn point(id: IdPoint) -> Self {
        Audience {
            points: vec![id],
            ..Default::default()
        }
    }

    pub fn cercle(groupe: Groupe, niveau: u8) -> Self {
        Audience {
            cercles: vec![Cercle { groupe, niveau }],
            ..Default::default()
        }
    }

    pub fn est_tous(&self) -> bool {
        self.cercles.is_empty() && self.rayon_km.is_none()
    }

    /// A post reserved for circles: it does not go on public topics.
    /// It can be relayable if the author chooses: their close ones then
    /// decide whether to circulate it (they are "the algorithm").
    pub fn reservee_aux_cercles(&self) -> bool {
        !self.cercles.is_empty()
    }

    /// Published only "around me" (`à la ronde`): it also circulates in the neighbourhood channel,
    /// like a hashtag, to the registered neighbours who follow "Around me".
    pub fn publie_au_quartier(&self) -> bool {
        self.cercles.is_empty() && self.rayon_km.is_some()
    }

    /// Is the contact (filed in `groupe` at `niveau`, at `distance_km`) part of the audience?
    pub fn inclut(&self, groupe: Option<Groupe>, niveau: u8, distance_km: Option<f64>) -> bool {
        if self.est_tous() {
            return true;
        }
        let par_cercle = groupe.is_some_and(|g| self.cercles.iter().any(|c| c.groupe == g && niveau <= c.niveau));
        let par_rayon = match (self.rayon_km, distance_km) {
            (Some(r), Some(d)) => d <= r as f64,
            _ => false,
        };
        par_cercle || par_rayon
    }

    pub fn decrire(&self) -> String {
        let mut parties: Vec<String> = self
            .cercles
            .iter()
            .map(|c| format!("{} {}", c.groupe, c.niveau))
            .collect();
        if let Some(r) = self.rayon_km {
            parties.push(format!("{r} km à la ronde"));
        }
        if self.publie_au_quartier() {
            parties.push("📍 quartier".into());
        }
        if parties.is_empty() {
            parties.push("Tous mes contacts".into());
        }
        for sujet in &self.sujets {
            parties.push(format!("#{sujet}"));
        }
        if !self.points.is_empty() {
            parties.push("◎ point".into());
        }
        parties.join(" · ")
    }

    fn valider(&self) -> Resultat<()> {
        if self.cercles.iter().any(|c| c.niveau == 0 || c.niveau > NIVEAUX) {
            return Err(Erreur::Refus(format!("niveau de cercle entre 1 et {NIVEAUX}")));
        }
        if self.rayon_km == Some(0) {
            return Err(Erreur::Refus("rayon de 0 km".into()));
        }
        if !self.sujets.is_empty() && self.reservee_aux_cercles() {
            return Err(Erreur::Refus(
                "un post réservé à des cercles ne peut pas être publié sur un sujet".into(),
            ));
        }
        if self.sujets.iter().any(|s| s.is_empty() || *s != normaliser_sujet(s)) {
            return Err(Erreur::Refus("sujet invalide".into()));
        }
        if !self.points.is_empty() {
            if self.points.len() > 1 || self.reservee_aux_cercles() {
                return Err(Erreur::Refus("un seul point, et pas de cercles".into()));
            }
            if self.rayon_km.is_some_and(|r| r > POINT_RAYON_MAX_KM) {
                return Err(Erreur::Refus(format!("{POINT_RAYON_MAX_KM} km au plus autour d'un point")));
            }
        }
        Ok(())
    }
}

/// Kind of publication. Everyone can write posts and replies; discussions, articles and
/// votations are unlocked by the experience score and limited per week (see `score.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Genre {
    /// Short post (500 characters), the default.
    #[default]
    Post,
    /// Opens a discussion thread (replacement for forum threads); `texte` is the opening message.
    Discussion { titre: String },
    /// A reply in a discussion: `discussion` is the id of the opening publication.
    Reponse { discussion: String },
    /// Long-form article (replacement for newsletters); `texte` is the body.
    Article { titre: String },
    /// A question put to an audience chosen by the author; `texte` is the question.
    /// Votes are signed ballots (`Bulletin`), counted after `cloture`.
    Votation { options: Vec<String>, cloture: u64 },
}

/// The advanced kinds, gated by score and quotas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GenreAvance {
    Discussion,
    Article,
    Votation,
}

impl GenreAvance {
    pub const TOUS: [GenreAvance; 3] = [GenreAvance::Discussion, GenreAvance::Article, GenreAvance::Votation];
}

impl Genre {
    pub fn avance(&self) -> Option<GenreAvance> {
        match self {
            Genre::Discussion { .. } => Some(GenreAvance::Discussion),
            Genre::Article { .. } => Some(GenreAvance::Article),
            Genre::Votation { .. } => Some(GenreAvance::Votation),
            Genre::Post | Genre::Reponse { .. } => None,
        }
    }

    pub fn titre(&self) -> Option<&str> {
        match self {
            Genre::Discussion { titre } | Genre::Article { titre } => Some(titre),
            _ => None,
        }
    }

    /// Maximum length of the text for this kind.
    pub fn texte_max(&self) -> usize {
        match self {
            Genre::Article { .. } => ARTICLE_MAX_CARACTERES,
            Genre::Votation { .. } => VOTATION_QUESTION_MAX_CARACTERES,
            _ => TEXTE_MAX_CARACTERES,
        }
    }
}

/// The signed part of a post.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuPost {
    pub auteur: CleAuteur,
    pub sequence: u64,
    pub horodatage: u64,
    pub nom_auteur: String,
    pub zone: String,
    pub texte: String,
    pub media: Option<Media>,
    /// Chosen by the author for each post: can others relay it?
    pub relayable: bool,
    pub audience: Audience,
    /// If this post is a relay: the relayed post, with its own signature.
    pub relais_de: Option<Box<Post>>,
    /// If this post is a new version: the identifier of the version it replaces.
    pub remplace: Option<String>,
    /// Language announced by the author (`None` for a relay: the original's language counts).
    pub langue: Option<Langue>,
    pub genre: Genre,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub contenu: ContenuPost,
    pub signature: Signature,
}

/// What is given to create a post.
pub struct Brouillon<'a> {
    pub texte: &'a str,
    pub media: Option<Media>,
    pub relayable: bool,
    pub audience: Audience,
    pub remplace: Option<String>,
    pub langue: Option<Langue>,
    pub genre: Genre,
}

impl Post {
    /// Creates and signs a post. The media must already have gone through `media::preparer`.
    pub fn creer(identite: &Identite, sequence: u64, brouillon: Brouillon) -> Resultat<Self> {
        brouillon.audience.valider()?;
        Self::signer(
            identite,
            sequence,
            brouillon.texte,
            brouillon.media,
            brouillon.relayable,
            brouillon.audience,
            None,
            brouillon.remplace,
            brouillon.langue,
            brouillon.genre,
        )
    }

    /// Relays a post: only if its author allows it and the chain is not too long.
    /// The relay goes to all the contacts of the person relaying, but keeps the radius
    /// of the original post: a local post stays local, even when relayed.
    pub fn relayer(
        identite: &Identite,
        sequence: u64,
        original: &Post,
        commentaire: &str,
        remplace: Option<String>,
    ) -> Resultat<Self> {
        let racine = original.racine();
        if !racine.contenu.relayable {
            return Err(Erreur::RelaisInterdit);
        }
        if original.profondeur() + 1 > RELAIS_MAX {
            return Err(Erreur::ChaineTropLongue);
        }
        if racine.contenu.auteur == identite.cle_publique() {
            return Err(Erreur::Refus("inutile de relayer son propre post".into()));
        }
        let audience = Audience {
            rayon_km: racine.contenu.audience.rayon_km,
            ..Default::default()
        };
        Self::signer(
            identite,
            sequence,
            commentaire,
            None,
            true,
            audience,
            Some(Box::new(original.clone())),
            remplace,
            None,
            Genre::Post,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn signer(
        identite: &Identite,
        sequence: u64,
        texte: &str,
        media: Option<Media>,
        relayable: bool,
        audience: Audience,
        relais_de: Option<Box<Post>>,
        remplace: Option<String>,
        langue: Option<Langue>,
        genre: Genre,
    ) -> Resultat<Self> {
        let contenu = ContenuPost {
            auteur: identite.cle_publique(),
            sequence,
            horodatage: maintenant_ms(),
            nom_auteur: identite.nom.clone(),
            zone: identite.zone.clone(),
            texte: texte.trim().to_string(),
            media,
            relayable,
            audience,
            relais_de,
            remplace,
            langue,
            genre,
        };
        valider_contenu(&contenu)?;
        let signature = identite.signer_avec_contexte(contexte::POST, &contenu)?;
        Ok(Post { contenu, signature })
    }

    /// Checks the signature, the limits and the whole relay chain.
    pub fn verifier(&self) -> Resultat<()> {
        valider_contenu(&self.contenu)?;
        self.contenu
            .auteur
            .verifier_avec_contexte(contexte::POST, &self.contenu, &self.signature)?;
        if let Some(original) = &self.contenu.relais_de {
            original.verifier()?;
            if !self.racine().contenu.relayable {
                return Err(Erreur::RelaisInterdit);
            }
            if self.profondeur() > RELAIS_MAX {
                return Err(Erreur::ChaineTropLongue);
            }
        }
        Ok(())
    }

    /// The original post, at the end of the relay chain.
    pub fn racine(&self) -> &Post {
        match &self.contenu.relais_de {
            Some(original) => original.racine(),
            None => self,
        }
    }

    pub fn profondeur(&self) -> usize {
        match &self.contenu.relais_de {
            Some(original) => 1 + original.profondeur(),
            None => 0,
        }
    }

    /// Names of the people who relayed, from the closest to the origin to the most recent.
    pub fn chaine_relais(&self) -> Vec<String> {
        let mut noms = Vec::new();
        let mut courant = self;
        while let Some(original) = &courant.contenu.relais_de {
            noms.push(courant.contenu.nom_auteur.clone());
            courant = original;
        }
        noms.reverse();
        noms
    }

    /// Lifetime of this publication: 7 days, 30 for an article, and a votation lives
    /// until a week after it closes. A relay lives as long as its original would.
    pub fn duree_vie(&self) -> u64 {
        match &self.racine().contenu.genre {
            Genre::Article { .. } => DUREE_VIE_ARTICLE_MS,
            Genre::Votation { cloture, .. } => cloture.saturating_sub(self.racine().contenu.horodatage) + DUREE_VIE_MS,
            _ => DUREE_VIE_MS,
        }
    }

    /// Has this publication outlived its lifetime (ignoring the showcase)?
    pub fn expire(&self, maintenant: u64) -> bool {
        self.contenu.horodatage.saturating_add(self.duree_vie()) < maintenant
    }

    /// Language that counts for the feed filter: the original's.
    pub fn langue(&self) -> Option<Langue> {
        self.racine().contenu.langue
    }

    pub fn est_relais(&self) -> bool {
        self.contenu.relais_de.is_some()
    }

    pub fn id(&self) -> String {
        let octets = postcard::to_stdvec(self).unwrap_or_default();
        blake3::hash(&octets).to_hex()[..32].to_string()
    }

    pub fn encoder(&self) -> Resultat<Vec<u8>> {
        Ok(postcard::to_stdvec(self)?)
    }

    pub fn decoder(octets: &[u8]) -> Resultat<Self> {
        Ok(postcard::from_bytes(octets)?)
    }

    pub fn poids(&self) -> usize {
        self.encoder().map(|o| o.len()).unwrap_or(0)
    }

    /// Hashtags of the original text, lowercase, without duplicates.
    pub fn hashtags(&self) -> Vec<String> {
        hashtags(&self.racine().contenu.texte)
    }
}

/// "#Rust" → "rust".
pub fn normaliser_sujet(sujet: &str) -> String {
    sujet
        .trim()
        .trim_start_matches('#')
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect::<String>()
        .to_lowercase()
}

/// Extracts the `#words` of a text (letters, digits, underscore), in lowercase.
pub fn hashtags(texte: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for (i, _) in texte.match_indices('#') {
        let mot: String = texte[i + 1..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let mot = mot.to_lowercase();
        if !mot.is_empty() && !tags.contains(&mot) {
            tags.push(mot);
        }
    }
    tags
}

fn valider_contenu(contenu: &ContenuPost) -> Resultat<()> {
    let longueur = contenu.texte.chars().count();
    if longueur > contenu.genre.texte_max() {
        return Err(Erreur::TexteTropLong(longueur));
    }
    valider_genre(contenu)?;
    if contenu.relais_de.is_some() {
        if contenu.media.is_some() {
            return Err(Erreur::MediaRefuse("un relais ne porte pas de média propre".into()));
        }
    } else if contenu.texte.is_empty() && contenu.media.is_none() {
        return Err(Erreur::PostVide);
    }
    if let Some(media) = &contenu.media {
        media.verifier()?;
    }
    Ok(())
}

fn valider_genre(contenu: &ContenuPost) -> Resultat<()> {
    let refus = |m: &str| Err(Erreur::Refus(m.into()));
    if contenu.relais_de.is_some() && contenu.genre != Genre::Post {
        return refus("un relais est un post simple");
    }
    if let Some(titre) = contenu.genre.titre() {
        let n = titre.trim().chars().count();
        if n == 0 || n > TITRE_MAX_CARACTERES {
            return refus("titre vide ou trop long");
        }
        if contenu.texte.is_empty() {
            return refus("il faut un texte");
        }
    }
    match &contenu.genre {
        Genre::Reponse { discussion } => {
            if discussion.is_empty() {
                return refus("réponse sans discussion");
            }
            if contenu.relayable {
                return refus("une réponse ne se relaie pas");
            }
        }
        Genre::Votation { options, cloture } => {
            if contenu.relayable {
                return refus("une votation ne se relaie pas");
            }
            if contenu.texte.is_empty() {
                return refus("il faut une question");
            }
            if options.len() < 2 || options.len() > VOTATION_OPTIONS_MAX {
                return refus("une votation a de 2 à 5 réponses possibles");
            }
            for o in options {
                let n = o.trim().chars().count();
                if n == 0 || n > VOTATION_OPTION_MAX_CARACTERES {
                    return refus("réponse possible vide ou trop longue");
                }
            }
            let duree = cloture.saturating_sub(contenu.horodatage);
            if !(VOTATION_DUREE_MIN_MS..=VOTATION_DUREE_MAX_MS).contains(&duree) {
                return refus("une votation dure de 1 à 14 jours");
            }
            if !contenu.audience.sujets.is_empty() && contenu.audience.reservee_aux_cercles() {
                return refus("audience invalide");
            }
        }
        _ => {}
    }
    Ok(())
}

/// A line of the manifest: a visible post, and whether it is in the showcase.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntreeManifeste {
    pub id: String,
    pub vitrine: bool,
}

/// What the author shows to a specific contact, right now. Signed, and specific to this recipient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuManifeste {
    pub auteur: CleAuteur,
    pub destinataire: CleAuteur,
    pub horodatage: u64,
    /// `false`: profile paused, nothing is visible.
    pub profil_actif: bool,
    pub entrees: Vec<EntreeManifeste>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifeste {
    pub contenu: ContenuManifeste,
    pub signature: Signature,
}

impl Manifeste {
    pub fn creer(
        identite: &Identite,
        destinataire: CleAuteur,
        profil_actif: bool,
        entrees: Vec<EntreeManifeste>,
    ) -> Resultat<Self> {
        if entrees.iter().filter(|e| e.vitrine).count() > VITRINE_MAX {
            return Err(Erreur::VitrinePleine(VITRINE_MAX));
        }
        let contenu = ContenuManifeste {
            auteur: identite.cle_publique(),
            destinataire,
            horodatage: maintenant_ms(),
            profil_actif,
            entrees,
        };
        let signature = identite.signer_avec_contexte(contexte::MANIFESTE, &contenu)?;
        Ok(Manifeste { contenu, signature })
    }

    pub fn verifier(&self) -> Resultat<()> {
        self.contenu
            .auteur
            .verifier_avec_contexte(contexte::MANIFESTE, &self.contenu, &self.signature)
    }

    pub fn contient(&self, id: &str) -> bool {
        self.contenu.entrees.iter().any(|e| e.id == id)
    }

    pub fn en_vitrine(&self, id: &str) -> bool {
        self.contenu.entrees.iter().any(|e| e.id == id && e.vitrine)
    }

    pub fn ids(&self) -> Vec<String> {
        self.contenu.entrees.iter().map(|e| e.id.clone()).collect()
    }
}

/// A post published on a topic, with its author's sponsorships: this is what
/// circulates in a topic's room, to people who do not know the author.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PublicationSujet {
    pub post: Post,
    pub parrainages: Vec<crate::Parrainage>,
    /// The author put it in their showcase (visible in the central street).
    pub vitrine: bool,
    /// The author's evidence bundle, so a stranger can check the tier of an advanced
    /// publication (P0-5). Carried with the first publication of a batch only.
    pub attestations: Option<crate::Attestations>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn personne(nom: &str) -> Identite {
        Identite::generer(nom, 46.52, 6.63).unwrap()
    }

    fn simple(texte: &str, relayable: bool) -> Brouillon<'_> {
        Brouillon {
            texte,
            media: None,
            relayable,
            audience: Audience::tous(),
            remplace: None,
            langue: Some(Langue::Francais),
            genre: Genre::Post,
        }
    }

    #[test]
    fn post_signe_et_verifie() {
        let post = Post::creer(&personne("Alice"), 1, simple("Qui me prête une perceuse ?", true)).unwrap();
        assert!(post.verifier().is_ok());
        let relu = Post::decoder(&post.encoder().unwrap()).unwrap();
        assert_eq!(relu, post);
        assert_eq!(relu.id(), post.id());
    }

    #[test]
    fn falsification_detectee() {
        let mut post = Post::creer(&personne("Alice"), 1, simple("Bonjour", false)).unwrap();
        post.contenu.relayable = true;
        assert!(post.verifier().is_err());
    }

    #[test]
    fn limite_de_500_caracteres() {
        let alice = personne("Alice");
        assert!(Post::creer(&alice, 1, simple(&"é".repeat(500), true)).is_ok());
        assert!(matches!(
            Post::creer(&alice, 1, simple(&"é".repeat(501), true)),
            Err(Erreur::TexteTropLong(501))
        ));
    }

    #[test]
    fn post_vide_refuse() {
        assert!(matches!(
            Post::creer(&personne("Alice"), 1, simple("   ", true)),
            Err(Erreur::PostVide)
        ));
    }

    #[test]
    fn chaine_de_relais_limitee_et_verifiable() {
        let noms = ["Alice", "Bob", "Carole", "David", "Emma"];
        let gens: Vec<Identite> = noms.iter().map(|n| personne(n)).collect();
        let mut post = Post::creer(&gens[0], 1, simple("Vide-grenier samedi", true)).unwrap();
        for (i, p) in gens.iter().enumerate().skip(1).take(RELAIS_MAX) {
            post = Post::relayer(p, 1, &post, "", None).unwrap();
            assert_eq!(post.profondeur(), i);
            assert!(post.verifier().is_ok());
        }
        assert_eq!(post.chaine_relais(), vec!["Bob", "Carole", "David"]);
        assert!(matches!(
            Post::relayer(&gens[4], 1, &post, "", None),
            Err(Erreur::ChaineTropLongue)
        ));
    }

    #[test]
    fn cercles_relayables_si_l_auteur_le_veut() {
        let alice = personne("Alice");
        let brouillon = |relayable| Brouillon {
            texte: "Mon fils cherche un apprentissage de menuisier",
            media: None,
            relayable,
            audience: Audience::cercle(Groupe::Famille, 2),
            remplace: None,
            langue: None,
            genre: Genre::Post,
        };
        let ferme = Post::creer(&alice, 1, brouillon(false)).unwrap();
        assert!(matches!(
            Post::relayer(&personne("Bob"), 1, &ferme, "", None),
            Err(Erreur::RelaisInterdit)
        ));
        let ouvert = Post::creer(&alice, 2, brouillon(true)).unwrap();
        let relais = Post::relayer(&personne("Bob"), 1, &ouvert, "Quelqu'un connaît ?", None).unwrap();
        assert!(relais.verifier().is_ok());
        assert!(
            relais.contenu.audience.est_tous(),
            "the relay goes to all of Bob's contacts"
        );
    }

    #[test]
    fn audience_par_niveau_et_rayon() {
        let a = Audience {
            cercles: vec![Cercle {
                groupe: Groupe::Famille,
                niveau: 2,
            }],
            rayon_km: Some(5),
            sujets: vec![],
            points: vec![],
        };
        assert!(a.inclut(Some(Groupe::Famille), 1, Some(30.0)), "level 1 included in 2");
        assert!(!a.inclut(Some(Groupe::Famille), 3, Some(30.0)), "level 3 excluded");
        assert!(a.inclut(Some(Groupe::Pro), 1, Some(4.0)), "within the radius");
        assert!(!a.inclut(Some(Groupe::Pro), 1, Some(12.0)));
        assert!(Audience::tous().inclut(None, 3, None));
    }

    #[test]
    fn extraction_des_hashtags() {
        assert_eq!(
            hashtags("Semis de #Tomates et #potager, encore #tomates !"),
            vec!["tomates", "potager"]
        );
    }
}
