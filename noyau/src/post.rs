//! Posts : texte court (500 caractères), média léger optionnel, signés par l'auteur.
//!
//! - Un **relais** est un post signé par la personne qui relaie et qui contient le
//!   post d'origine, signature comprise : la chaîne est infalsifiable.
//! - Une **modification** est un nouveau post qui en remplace un autre (`remplace`).
//! - Le **manifeste** dit à chaque contact quels posts il a le droit de voir maintenant :
//!   ce qui n'y figure plus disparaît chez lui.

use std::fmt;

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::limites::{NIVEAUX, RELAIS_MAX, TEXTE_MAX_CARACTERES, VITRINE_MAX};
use crate::{maintenant_ms, CleAuteur, Erreur, Identite, Media, Resultat};

/// Les groupes dans lesquels on range ses contacts.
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

/// Un groupe jusqu'à un niveau : niveau 1 = les proches, 2 inclut 1, 3 inclut 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cercle {
    pub groupe: Groupe,
    pub niveau: u8,
}

/// À qui s'adresse un post : des cercles (groupe et niveau), et/ou les contacts
/// à moins de `rayon_km`. Rien de choisi = tous mes contacts.
/// `sujets` : en plus, publié sur ces sujets, visibles par ceux qui les suivent,
/// même s'ils ne me connaissent pas (choix volontaire des deux côtés).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audience {
    pub cercles: Vec<Cercle>,
    pub rayon_km: Option<u16>,
    pub sujets: Vec<String>,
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

    /// Tous mes contacts, et aussi publié sur ces sujets.
    pub fn sujets(sujets: &[&str]) -> Self {
        Audience {
            sujets: sujets.iter().map(|s| normaliser_sujet(s)).collect(),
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

    /// Un post réservé à des cercles : il ne va pas sur les sujets publics.
    /// Il peut être relayable si l'auteur le choisit : ce sont alors ses proches qui
    /// décident de le faire circuler (ils sont « l'algorithme »).
    pub fn reservee_aux_cercles(&self) -> bool {
        !self.cercles.is_empty()
    }

    /// Publié seulement « à la ronde » : il circule aussi dans le canal du quartier,
    /// comme un hashtag, vers les voisins inscrits qui suivent « Autour de moi ».
    pub fn publie_au_quartier(&self) -> bool {
        self.cercles.is_empty() && self.rayon_km.is_some()
    }

    /// Le contact (rangé dans `groupe` au `niveau`, à `distance_km`) fait-il partie de l'audience ?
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
        Ok(())
    }
}

/// La partie signée d'un post.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuPost {
    pub auteur: CleAuteur,
    pub sequence: u64,
    pub horodatage: u64,
    pub nom_auteur: String,
    pub zone: String,
    pub texte: String,
    pub media: Option<Media>,
    /// Choisi par l'auteur pour chaque post : les autres peuvent-ils le relayer ?
    pub relayable: bool,
    pub audience: Audience,
    /// Si ce post est un relais : le post relayé, avec sa propre signature.
    pub relais_de: Option<Box<Post>>,
    /// Si ce post est une nouvelle version : l'identifiant de la version remplacée.
    pub remplace: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub contenu: ContenuPost,
    pub signature: Signature,
}

/// Ce qu'on donne pour créer un post.
pub struct Brouillon<'a> {
    pub texte: &'a str,
    pub media: Option<Media>,
    pub relayable: bool,
    pub audience: Audience,
    pub remplace: Option<String>,
}

impl Post {
    /// Crée et signe un post. Le média doit déjà être passé par `media::preparer`.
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
        )
    }

    /// Relaie un post : seulement si son auteur l'autorise et si la chaîne n'est pas trop longue.
    /// Le relais va à tous les contacts de la personne qui relaie, mais garde le rayon
    /// du post d'origine : un post local reste local, même relayé.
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
        };
        valider_contenu(&contenu)?;
        let signature = identite.signer(&postcard::to_stdvec(&contenu)?);
        Ok(Post { contenu, signature })
    }

    /// Vérifie la signature, les limites et toute la chaîne de relais.
    pub fn verifier(&self) -> Resultat<()> {
        valider_contenu(&self.contenu)?;
        let message = postcard::to_stdvec(&self.contenu)?;
        self.contenu.auteur.verifier(&message, &self.signature)?;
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

    /// Le post d'origine, au bout de la chaîne de relais.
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

    /// Noms des personnes qui ont relayé, de la plus proche de l'origine à la plus récente.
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

    /// Hashtags du texte d'origine, en minuscules, sans doublon.
    pub fn hashtags(&self) -> Vec<String> {
        hashtags(&self.racine().contenu.texte)
    }
}

/// « #Rust » → « rust ».
pub fn normaliser_sujet(sujet: &str) -> String {
    sujet
        .trim()
        .trim_start_matches('#')
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect::<String>()
        .to_lowercase()
}

/// Extrait les `#mots` d'un texte (lettres, chiffres, tiret bas), en minuscules.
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
    if longueur > TEXTE_MAX_CARACTERES {
        return Err(Erreur::TexteTropLong(longueur));
    }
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

/// Une ligne du manifeste : un post visible, et s'il est en vitrine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntreeManifeste {
    pub id: String,
    pub vitrine: bool,
}

/// Ce que l'auteur montre à un contact précis, maintenant. Signé, et propre à ce destinataire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuManifeste {
    pub auteur: CleAuteur,
    pub destinataire: CleAuteur,
    pub horodatage: u64,
    /// `false` : profil en pause, rien n'est visible.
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
        let signature = identite.signer(&postcard::to_stdvec(&contenu)?);
        Ok(Manifeste { contenu, signature })
    }

    pub fn verifier(&self) -> Resultat<()> {
        let message = postcard::to_stdvec(&self.contenu)?;
        self.contenu.auteur.verifier(&message, &self.signature)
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

/// Un post publié sur un sujet, avec les parrainages de son auteur : c'est ce qui
/// circule dans le salon d'un sujet, vers des gens qui ne connaissent pas l'auteur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PublicationSujet {
    pub post: Post,
    pub parrainages: Vec<crate::Parrainage>,
    /// L'auteur l'a mis dans sa vitrine (visible dans la rue centrale).
    pub vitrine: bool,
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
            "le relais va à tous les contacts de Bob"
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
        };
        assert!(a.inclut(Some(Groupe::Famille), 1, Some(30.0)), "niveau 1 inclus dans 2");
        assert!(!a.inclut(Some(Groupe::Famille), 3, Some(30.0)), "niveau 3 exclu");
        assert!(a.inclut(Some(Groupe::Pro), 1, Some(4.0)), "dans le rayon");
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
