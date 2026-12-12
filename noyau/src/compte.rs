//! Facade used by the node, the mobile interface and the simulation.
//! This is where the rules are decided: who can see what, what is accepted,
//! what expires, what is displayed.

use crate::depot::{Contact, Depot, Liste, Statut};
use crate::limites::{NIVEAUX, RELAIS_MAX};
use crate::post::{Brouillon, EntreeManifeste};
use crate::synchro::{self, Acces, Demande, Hebergement, Reponse, Source};
use crate::{
    geohash, maintenant_ms, media, Audience, CleAuteur, Erreur, Groupe, Identite, Invitation, Manifeste, Media,
    Parrainage, Post, Resultat,
};

const REGLAGE_PAUSE: &str = "profil_en_pause";

/// What is remembered about an unknown author met on a public channel:
/// how they arrived, their sponsors, and what they keep in their showcase.
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub(crate) struct AuteurDeSujet {
    pub(crate) sujet: String,
    pub(crate) quartier: bool,
    pub(crate) parrains: Vec<String>,
    pub(crate) vitrine: Vec<String>,
}

pub(crate) fn cle_auteur_sujet(cle: &CleAuteur) -> String {
    format!("sujet_auteur:{}", cle.hex())
}

pub struct Compte {
    pub(crate) depot: Box<dyn Depot>,
    pub(crate) identite: Identite,
}

/// How I know the author of a post: the chain of trust displayed on each card.
#[derive(Clone, Debug, PartialEq)]
pub enum Lien {
    Moi,
    /// Direct contact, met in person (signed meeting).
    Contact,
    /// Direct contact marked "met" before 0.7, without a signed meeting yet: to confirm at
    /// the next encounter.
    ContactAConfirmer,
    /// Contact accepted online (via a topic), not yet met in person.
    ContactEnLigne,
    /// Not a contact: the post reached me through this contact, who relayed it.
    ConnuVia(String),
    /// Not a contact: published on a topic I follow.
    ViaSujet(String),
    /// Not a contact: a neighbour, published "around me" (`à la ronde`) near my home.
    ViaQuartier,
    /// Not a contact: published in the channel of a Tilo point I follow (its title).
    ViaPoint(String),
    /// Passage contact (`passage.rs`): a stranger I exchange with about this point. Nobody I
    /// know vouches for them; it expires unless we meet.
    Passage { point: crate::IdPoint },
    Inconnu,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Confiance {
    pub lien: Lien,
    /// Names of the author's known sponsors: "sponsored by …".
    pub parrains: Vec<String>,
}

/// Result of a synchronisation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bilan {
    pub nouveaux: usize,
    /// Copies erased because the author no longer shows them.
    pub retires: usize,
    pub rejetes: usize,
    /// Direct messages received.
    pub messages: usize,
    /// Votation ballots received.
    pub bulletins: usize,
    /// Of `rejetes`: advanced publications refused because their author's tier (observed by
    /// me) or quota does not allow them (P0-5).
    pub rejetes_palier: usize,
    /// New jury decisions received.
    pub decisions: usize,
    /// Sealed envelopes opened (passage messages, votes on my points).
    pub enveloppes: usize,
}

impl Compte {
    pub fn ouvrir(depot: Box<dyn Depot>) -> Resultat<Self> {
        let identite = depot.identite()?.ok_or(Erreur::PasDIdentite)?;
        Ok(Compte { depot, identite })
    }

    /// Creates an account. Only the 5 km zone is kept, not the exact position.
    pub fn creer(depot: Box<dyn Depot>, nom: &str, lat: f64, lon: f64) -> Resultat<Self> {
        Self::avec_identite(depot, Identite::generer(nom, lat, lon)?)
    }

    /// Another device of the same owner (personal node): same identity, separate store.
    pub fn avec_identite(mut depot: Box<dyn Depot>, identite: Identite) -> Resultat<Self> {
        depot.enregistrer_identite(&identite)?;
        Ok(Compte { depot, identite })
    }

    pub fn identite(&self) -> &Identite {
        &self.identite
    }

    pub fn cle(&self) -> CleAuteur {
        self.identite.cle_publique()
    }

    pub fn depot(&self) -> &dyn Depot {
        self.depot.as_ref()
    }

    // --- Contacts and sponsorship ---

    pub fn invitation_brute(&self, adresse_reseau: Option<String>) -> Resultat<Invitation> {
        Ok(self
            .identite
            .invitation(adresse_reseau, self.depot.parrainages_recus()?))
    }

    /// My long-lived online invitation (`inv2…`, signed, valid 30 days): it creates an online
    /// contact only. Meeting in person goes through `commencer_rencontre` (`rdv1…`).
    pub fn invitation(&self, adresse_reseau: Option<String>) -> Resultat<String> {
        self.invitation_durable(adresse_reseau, crate::limites::INVITATION_DURABLE_MAX_MS)
    }

    /// Adds a contact from an online invitation (`inv2…`): online only, never "met".
    /// Unsigned `inv1…` invitations (before 0.7) are refused: a screenshot used to create a
    /// contact "met in person" (security brief P0-4).
    pub fn ajouter_contact(&mut self, invitation: &str) -> Resultat<Invitation> {
        let texte = invitation.trim();
        if texte.starts_with("inv1") {
            return Err(Erreur::InvitationIllisible(
                "ancienne invitation (avant 0.7) : rencontrez-vous, ou demandez une nouvelle invitation".into(),
            ));
        }
        self.ajouter_invitation_durable(texte)
    }

    /// Adds (or updates) a contact. A new contact is filed by default
    /// in "Acquaintances" (`Connaissances`), level 3, as an online contact: only a signed
    /// meeting (`rencontre.rs`) makes it "met".
    pub fn ajouter_invitation(&mut self, invitation: &Invitation) -> Resultat<()> {
        if invitation.cle == self.cle() {
            return Err(Erreur::Refus("c'est votre propre invitation".into()));
        }
        let mut parrainages = invitation.parrainages.clone();
        parrainages.retain(|p| p.verifier().is_ok() && p.contenu.filleul == invitation.cle);
        let nouveau = self.depot.contact(&invitation.cle)?.is_none();
        let mut contact = self.depot.contact(&invitation.cle)?.unwrap_or_else(|| {
            let mut c = Contact::nouveau(invitation.cle, invitation.nom.clone(), invitation.zone.clone());
            c.groupe = Some(Groupe::Connaissances);
            c
        });
        contact.nom = invitation.nom.clone();
        contact.zone = invitation.zone.clone();
        contact.adresse_reseau = invitation.adresse_reseau.clone().or(contact.adresse_reseau);
        for p in parrainages {
            if !contact
                .parrainages
                .iter()
                .any(|q| q.contenu.parrain == p.contenu.parrain)
            {
                contact.parrainages.push(p);
            }
        }
        self.depot.enregistrer_contact(&contact)?;
        if nouveau {
            self.noter_ajout_contact(&invitation.cle)?;
        }
        Ok(())
    }

    /// Files a contact in a group, at the desired level (1 = close).
    pub fn classer(&mut self, cle: &CleAuteur, groupe: Option<Groupe>, niveau: u8) -> Resultat<()> {
        if niveau == 0 || niveau > NIVEAUX {
            return Err(Erreur::Refus(format!("niveau entre 1 et {NIVEAUX}")));
        }
        let mut contact = self.depot.contact(cle)?.ok_or(Erreur::AuteurInconnu)?;
        contact.groupe = groupe;
        contact.niveau = niveau;
        self.depot.enregistrer_contact(&contact)?;
        self.noter_contact_classe(cle)
    }

    /// Adds a contact known online (via a topic), after acceptance on both sides.
    /// They are filed in "Acquaintances" (`Connaissances`), level 3, and marked "not yet met in person".
    pub fn ajouter_contact_en_ligne(&mut self, invitation: &Invitation) -> Resultat<()> {
        self.ajouter_invitation(invitation)?;
        self.depot.definir_reglage(&cle_auteur_sujet(&invitation.cle), None)
    }

    /// Vouches for a person you have met. The sponsorship is to be passed on to them.
    /// Only for someone met in person.
    pub fn parrainer(&mut self, filleul: &Invitation) -> Resultat<Parrainage> {
        if self.score()?.points < 0 {
            return Err(Erreur::Refus(
                "score d'expérience négatif : vous ne pouvez plus vous porter garant pour l'instant".into(),
            ));
        }
        // Only a contact met in person, with a signed meeting (security brief P0-1 and P0-4:
        // a stranger's invitation, then a screenshot, used to pass).
        let mut contact = match self.depot.contact(&filleul.cle)? {
            Some(c) if c.rencontre_prouvee() => c,
            _ => {
                return Err(Erreur::Refus(
                    "on ne parraine que des personnes rencontrées en vrai".into(),
                ))
            }
        };
        let moi = self.cle();
        let deja = contact.parrainages.iter().any(|p| p.contenu.parrain == moi);
        // Their sponsors, as known from their invitation and from what I already had.
        let mut ses_parrains: Vec<CleAuteur> = contact.parrainages.iter().map(|p| p.contenu.parrain).collect();
        for p in &filleul.parrainages {
            if p.contenu.filleul == filleul.cle && p.verifier().is_ok() && !ses_parrains.contains(&p.contenu.parrain) {
                ses_parrains.push(p.contenu.parrain);
            }
        }
        let rencontre = contact.rencontre.clone().ok_or(Erreur::AuteurInconnu)?;
        let parrainage = self.identite.parrainer(filleul, &rencontre)?;

        contact.parrainages.retain(|p| p.contenu.parrain != moi);
        contact.parrainages.push(parrainage.clone());
        self.depot.enregistrer_contact(&contact)?;
        if !deja {
            let partages = self.parrains_partages(&filleul.cle, &ses_parrains)?;
            self.gagner_parrainage(crate::score::SensParrainage::Donne, partages)?;
        }
        Ok(parrainage)
    }

    /// Records a sponsorship received: it will travel in my invitations.
    pub fn recevoir_parrainage(&mut self, parrainage: &Parrainage) -> Resultat<()> {
        parrainage.verifier()?;
        if parrainage.contenu.filleul != self.cle() {
            return Err(Erreur::Refus("ce parrainage concerne quelqu'un d'autre".into()));
        }
        let nouveau = !self
            .depot
            .parrainages_recus()?
            .iter()
            .any(|p| p.contenu.parrain == parrainage.contenu.parrain);
        // Points only from someone I met in person myself (P0-2): a signature from a key
        // generated a second ago stays valid and visible, but is worth nothing.
        // Density is measured before recording this sponsorship.
        let parrain = parrainage.contenu.parrain;
        let mut partages = None;
        if nouveau {
            if let Some(c) = self.depot.contact(&parrain)?.filter(|c| c.rencontre_prouvee()) {
                let ses_parrains: Vec<CleAuteur> = c.parrainages.iter().map(|p| p.contenu.parrain).collect();
                partages = Some(self.parrains_partages(&parrain, &ses_parrains)?);
            }
        }
        self.depot.ajouter_parrainage_recu(parrainage)?;
        if let Some(partages) = partages {
            self.gagner_parrainage(crate::score::SensParrainage::Recu, partages)?;
        }
        Ok(())
    }

    /// How dense the sponsorship ring between me and `autre` already is: the sponsors we
    /// share, plus one if they already vouch for me (reciprocity).
    fn parrains_partages(&self, autre: &CleAuteur, ses_parrains: &[CleAuteur]) -> Resultat<usize> {
        let mes_parrains: Vec<CleAuteur> = self
            .depot
            .parrainages_recus()?
            .iter()
            .map(|p| p.contenu.parrain)
            .collect();
        let communs = ses_parrains
            .iter()
            .filter(|p| mes_parrains.contains(p) && *p != autre)
            .count();
        let reciproque = usize::from(mes_parrains.contains(autre) || ses_parrains.contains(&self.cle()));
        Ok(communs + reciproque)
    }

    pub fn parrainages_recus(&self) -> Resultat<Vec<Parrainage>> {
        self.depot.parrainages_recus()
    }

    pub fn contacts(&self) -> Resultat<Vec<Contact>> {
        self.depot.contacts()
    }

    pub fn contact(&self, cle: &CleAuteur) -> Resultat<Option<Contact>> {
        self.depot.contact(cle)
    }

    pub fn est_contact(&self, cle: &CleAuteur) -> Resultat<bool> {
        Ok(self.depot.contact(cle)?.is_some())
    }

    pub fn retirer_contact(&mut self, cle: &CleAuteur) -> Resultat<()> {
        self.oublier_notes_contact(cle)?;
        self.depot.retirer_contact(cle)
    }

    // --- Publishing ---

    /// Publishes a post. `fichier` is the raw image or GIF chosen by the user:
    /// it is slimmed down automatically before being signed.
    pub fn publier(
        &mut self,
        texte: &str,
        fichier: Option<&[u8]>,
        relayable: bool,
        audience: Audience,
    ) -> Resultat<Post> {
        let media = fichier.map(media::preparer).transpose()?;
        self.publier_media(texte, media, relayable, audience)
    }

    pub fn publier_media(
        &mut self,
        texte: &str,
        media: Option<Media>,
        relayable: bool,
        audience: Audience,
    ) -> Resultat<Post> {
        let brouillon = Brouillon {
            texte,
            media,
            relayable,
            audience,
            remplace: None,
            langue: Some(self.langue()?),
            genre: crate::Genre::Post,
        };
        self.verifier_pas_bloque()?;
        self.verifier_publication_point(&brouillon.audience)?;
        let post = Post::creer(&self.identite, self.prochaine_sequence()?, brouillon)?;
        self.enregistrer_le_mien(&post, Statut::Actif)?;
        self.gagner(crate::score::Action::Publier)?;
        Ok(post)
    }

    /// Edits one of my posts: a new version replaces the old one everywhere.
    /// `media`: `None` keeps the current media, `Some(None)` removes it.
    pub fn modifier(&mut self, id: &str, texte: &str, media: Option<Option<Media>>) -> Resultat<Post> {
        let ancien = self.mon_post(id)?;
        self.verifier_pas_bloque()?;
        if ancien.est_relais() {
            return Err(Erreur::Refus("un relais ne se modifie pas : retirez-le".into()));
        }
        if matches!(ancien.contenu.genre, crate::Genre::Votation { .. }) {
            return Err(Erreur::Refus("une votation ne se modifie pas : retirez-la".into()));
        }
        // An edit required by a jury: the new version is visible again.
        let statut = match self.depot.statut(id)?.unwrap_or(Statut::Actif) {
            Statut::Moderation => Statut::Actif,
            s => s,
        };
        let brouillon = Brouillon {
            texte,
            media: media.unwrap_or(ancien.contenu.media.clone()),
            relayable: ancien.contenu.relayable,
            audience: ancien.contenu.audience.clone(),
            remplace: Some(id.to_string()),
            langue: ancien.contenu.langue,
            genre: ancien.contenu.genre.clone(),
        };
        let nouveau = Post::creer(&self.identite, self.prochaine_sequence()?, brouillon)?;
        self.enregistrer_le_mien(&nouveau, statut)?;
        self.depot.supprimer_post(id)?;
        self.depot.definir_statut(id, None)?;
        Ok(nouveau)
    }

    /// Relays a post to my contacts: each relay extends the reach by one notch.
    pub fn relayer(&mut self, original: &Post, commentaire: &str) -> Resultat<Post> {
        self.verifier_pas_bloque()?;
        let relais = Post::relayer(&self.identite, self.prochaine_sequence()?, original, commentaire, None)?;
        self.enregistrer_le_mien(&relais, Statut::Actif)?;
        self.gagner(crate::score::Action::Relayer)?;
        Ok(relais)
    }

    pub fn peut_relayer(&self, post: &Post) -> Resultat<()> {
        if !post.racine().contenu.relayable {
            return Err(Erreur::RelaisInterdit);
        }
        if post.racine().contenu.auteur == self.cle() {
            return Err(Erreur::Refus("c'est votre post".into()));
        }
        if post.profondeur() + 1 > RELAIS_MAX {
            return Err(Erreur::ChaineTropLongue);
        }
        let deja = self.mes_posts()?.iter().any(|p| {
            p.contenu
                .relais_de
                .as_ref()
                .is_some_and(|o| o.racine().id() == post.racine().id())
        });
        if deja {
            return Err(Erreur::Refus("vous l'avez déjà relayé".into()));
        }
        Ok(())
    }

    /// Suspends (or reactivates) one of my posts: it disappears on others' side at the next exchange.
    pub fn suspendre(&mut self, id: &str, oui: bool) -> Resultat<()> {
        self.mon_post(id)?;
        match self.depot.statut(id)? {
            Some(Statut::Moderation) => Err(Erreur::Refus(
                "un jury a demandé une modification : modifiez ce post pour qu'il revienne".into(),
            )),
            _ => self
                .depot
                .definir_statut(id, Some(if oui { Statut::Suspendu } else { Statut::Actif })),
        }
    }

    /// Permanently deletes one of my posts (and all its copies, at the next exchange).
    pub fn retirer(&mut self, id: &str) -> Resultat<()> {
        self.mon_post(id)?;
        self.depot.supprimer_post(id)?;
        self.depot.definir_statut(id, None)
    }

    /// Moderation: suspends one of my posts while a report is being reviewed, or lifts the suspension.
    pub fn moderation(&mut self, id: &str, en_examen: bool) -> Resultat<()> {
        self.mon_post(id)?;
        self.depot
            .definir_statut(id, Some(if en_examen { Statut::Moderation } else { Statut::Actif }))
    }

    pub fn statut(&self, id: &str) -> Resultat<Option<Statut>> {
        self.depot.statut(id)
    }

    /// Pauses my whole profile (or reactivates it): posts and profile invisible at once.
    pub fn mettre_en_pause(&mut self, oui: bool) -> Resultat<()> {
        self.depot
            .definir_reglage(REGLAGE_PAUSE, if oui { Some(&[1]) } else { None })
    }

    pub fn en_pause(&self) -> Resultat<bool> {
        Ok(self.depot.reglage(REGLAGE_PAUSE)?.is_some())
    }

    pub(crate) fn mon_post(&self, id: &str) -> Resultat<Post> {
        match self.depot.post(id)? {
            Some(p) if p.contenu.auteur == self.cle() => Ok(p),
            Some(_) => Err(Erreur::Refus("ce post n'est pas à vous".into())),
            None => Err(Erreur::Refus("post introuvable".into())),
        }
    }

    pub(crate) fn prochaine_sequence(&self) -> Resultat<u64> {
        Ok(self.depot.curseur(&self.cle())? + 1)
    }

    pub(crate) fn enregistrer_le_mien(&mut self, post: &Post, statut: Statut) -> Resultat<()> {
        self.depot.inserer_post(post)?;
        self.depot.definir_statut(&post.id(), Some(statut))?;
        let cle = self.cle();
        self.depot.avancer_curseur(&cle, post.contenu.sequence)
    }

    // --- Showcase ---

    pub fn vitrine(&self) -> Resultat<Vec<String>> {
        Ok(self
            .depot
            .statuts()?
            .into_iter()
            .filter(|(_, s)| *s == Statut::Vitrine)
            .map(|(i, _)| i)
            .collect())
    }

    /// Adds or removes one of my posts from my showcase. Returns `true` if it is now in it.
    pub fn basculer_vitrine(&mut self, id: &str) -> Resultat<bool> {
        let post = self.mon_post(id)?;
        if post.est_relais() {
            return Err(Erreur::Refus("seuls vos propres posts vont dans votre vitrine".into()));
        }
        match self.depot.statut(id)? {
            Some(Statut::Vitrine) => {
                self.depot.definir_statut(id, Some(Statut::Actif))?;
                Ok(false)
            }
            Some(Statut::Actif) => {
                let place = self.score()?.capacite_vitrine();
                if self.vitrine()?.len() >= place {
                    return Err(Erreur::VitrinePleine(place));
                }
                self.depot.definir_statut(id, Some(Statut::Vitrine))?;
                Ok(true)
            }
            _ => Err(Erreur::Refus("un post suspendu ne va pas en vitrine".into())),
        }
    }

    /// Is this post in the showcase (mine, or according to its author's manifest)?
    pub fn en_vitrine(&self, post: &Post) -> Resultat<bool> {
        let id = post.id();
        if post.contenu.auteur == self.cle() {
            return Ok(self.depot.statut(&id)? == Some(Statut::Vitrine));
        }
        if let Some(m) = self.depot.manifeste(&post.contenu.auteur)? {
            if self.est_contact(&post.contenu.auteur)? {
                return Ok(m.en_vitrine(&id));
            }
        }
        Ok(self
            .memo_inconnu(&post.contenu.auteur)?
            .is_some_and(|a| a.vitrine.contains(&id)))
    }

    pub(crate) fn memo_inconnu(&self, cle: &CleAuteur) -> Resultat<Option<AuteurDeSujet>> {
        Ok(self
            .depot
            .reglage(&cle_auteur_sujet(cle))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    // --- Protection ---

    pub fn masquer(&mut self, cle: &CleAuteur, oui: bool) -> Resultat<()> {
        self.depot.modifier_liste(Liste::Masques, cle, oui)
    }

    /// Restrict: they receive nothing any more, and what they already have disappears at the next exchange.
    pub fn restreindre(&mut self, cle: &CleAuteur, oui: bool) -> Resultat<()> {
        self.depot.modifier_liste(Liste::Restreints, cle, oui)
    }

    pub fn liste(&self, liste: Liste) -> Resultat<Vec<CleAuteur>> {
        self.depot.liste(liste)
    }

    // --- Reading ---

    /// The feed: my posts and those of my contacts, newest to oldest,
    /// without the muted people, filtered by my language preferences
    /// (see `definir_filtre_langues`). Nothing else: no algorithm.
    pub fn fil(&self, limite: usize) -> Resultat<Vec<Post>> {
        let langues = self.filtre_langues()?;
        Ok(self
            .fil_complet(usize::MAX)?
            .into_iter()
            .filter(|p| crate::langue::passe_le_filtre(p, &langues))
            .take(limite)
            .collect())
    }

    /// Every post I can see, whatever its language (hidden authors excluded).
    /// Use this to look a post up by id.
    pub fn fil_complet(&self, limite: usize) -> Resultat<Vec<Post>> {
        let masques = self.depot.liste(Liste::Masques)?;
        // Reported by me, or removed / to edit by a jury: hidden for me (my own posts stay
        // in my feed, marked, so that I can edit them).
        let racines_masquees = self.racines_masquees()?;
        let moi = self.cle();
        Ok(self
            .depot
            .posts(usize::MAX)?
            .into_iter()
            .filter(|p| !masques.contains(&p.contenu.auteur) && !masques.contains(&p.racine().contenu.auteur))
            .filter(|p| p.racine().contenu.auteur == moi || !racines_masquees.contains(&p.racine().id()))
            .take(limite)
            .collect())
    }

    pub fn mes_posts(&self) -> Resultat<Vec<Post>> {
        let moi = self.cle();
        Ok(self
            .depot
            .posts(usize::MAX)?
            .into_iter()
            .filter(|p| p.contenu.auteur == moi)
            .collect())
    }

    /// How I know the (original) author of this post.
    pub fn confiance(&self, post: &Post) -> Resultat<Confiance> {
        let racine = post.racine();
        let auteur = racine.contenu.auteur;
        if auteur == self.cle() {
            let parrains = self
                .depot
                .parrainages_recus()?
                .iter()
                .map(|p| p.contenu.nom_parrain.clone())
                .collect();
            return Ok(Confiance {
                lien: Lien::Moi,
                parrains,
            });
        }
        if let Some(contact) = self.depot.contact(&auteur)? {
            let parrains = contact
                .parrainages
                .iter()
                .map(|p| p.contenu.nom_parrain.clone())
                .collect();
            let lien = if contact.rencontre_prouvee() {
                Lien::Contact
            } else if contact.a_confirmer() {
                Lien::ContactAConfirmer
            } else {
                Lien::ContactEnLigne
            };
            return Ok(Confiance { lien, parrains });
        }
        if post.est_relais() && self.est_contact(&post.contenu.auteur)? {
            return Ok(Confiance {
                lien: Lien::ConnuVia(post.contenu.nom_auteur.clone()),
                parrains: vec![],
            });
        }
        if let Some(titre) = self.point_du_post(racine)? {
            let parrains = self.memo_inconnu(&auteur)?.map(|a| a.parrains).unwrap_or_default();
            return Ok(Confiance {
                lien: Lien::ViaPoint(titre),
                parrains,
            });
        }
        if let Some(brut) = self.depot.reglage(&cle_auteur_sujet(&auteur))? {
            if let Ok(a) = postcard::from_bytes::<AuteurDeSujet>(&brut) {
                // How this post arrived: a topic I follow, otherwise the neighbourhood.
                let suivis = self.sujets_suivis()?;
                let audience = &racine.contenu.audience;
                let lien = match audience.sujets.iter().find(|s| suivis.contains(s)) {
                    Some(s) => Lien::ViaSujet(s.clone()),
                    None if audience.publie_au_quartier() => Lien::ViaQuartier,
                    None if a.quartier && a.sujet.is_empty() => Lien::ViaQuartier,
                    None => Lien::ViaSujet(a.sujet),
                };
                return Ok(Confiance {
                    lien,
                    parrains: a.parrains,
                });
            }
        }
        Ok(Confiance {
            lien: Lien::Inconnu,
            parrains: vec![],
        })
    }

    // --- Who sees what ---

    /// Is this contact allowed to see this post (mine), right now?
    pub fn visible_pour(&self, post: &Post, contact: &Contact) -> Resultat<bool> {
        let statut = self.depot.statut(&post.id())?;
        if !statut.is_some_and(|s| s.visible()) {
            return Ok(false);
        }
        if statut != Some(Statut::Vitrine) && post.expire(maintenant_ms()) {
            return Ok(false);
        }
        // For a relay, the radius is measured from the original author's zone.
        let distance = geohash::distance_km(&post.racine().contenu.zone, &contact.zone);
        Ok(post.contenu.audience.inclut(contact.groupe, contact.niveau, distance))
    }

    /// The signed manifest I show to this contact.
    pub fn manifeste_pour(&self, destinataire: &CleAuteur, muet: bool) -> Resultat<Manifeste> {
        let pause = self.en_pause()?;
        let mut entrees = Vec::new();
        if !muet && !pause {
            if let Some(contact) = self.depot.contact(destinataire)? {
                for post in self.mes_posts()? {
                    if self.visible_pour(&post, &contact)? {
                        let id = post.id();
                        let vitrine = self.depot.statut(&id)? == Some(Statut::Vitrine);
                        entrees.push(EntreeManifeste { id, vitrine });
                    }
                }
            }
        }
        Manifeste::creer(&self.identite, *destinataire, !pause, entrees)
    }

    // --- Expiration ---

    /// Deletes posts older than their lifetime, except those in the showcase.
    pub fn purger(&mut self) -> Resultat<usize> {
        let maintenant = maintenant_ms();
        let mut supprimes = 0;
        for post in self.depot.posts(usize::MAX)? {
            if post.expire(maintenant) && !self.en_vitrine(&post)? {
                let id = post.id();
                self.depot.supprimer_post(&id)?;
                if post.contenu.auteur == self.cle() {
                    self.depot.definir_statut(&id, None)?;
                }
                supprimes += 1;
            }
        }
        supprimes += self.purger_points()?;
        supprimes += self.purger_passages()?;
        Ok(supprimes)
    }

    /// Forgets a person who has left the network: their posts (and their relays) disappear.
    /// In the real app, this is the effect of crypto-shredding: without their key, nothing is readable any more.
    pub fn oublier(&mut self, cle: &CleAuteur) -> Resultat<usize> {
        let mut supprimes = 0;
        for post in self.depot.posts(usize::MAX)? {
            if post.racine().contenu.auteur == *cle || post.contenu.auteur == *cle {
                self.depot.supprimer_post(&post.id())?;
                supprimes += 1;
            }
        }
        self.depot.retirer_contact(cle)?;
        self.maintenir_relais()?;
        Ok(supprimes)
    }

    // --- Synchronisation ---

    /// Prepares a request for the device that serves `auteur`.
    pub fn demande(&self, auteur: CleAuteur, contexte_serveur: &[u8], contexte_moi: &[u8]) -> Resultat<Demande> {
        let horodatage = maintenant_ms();
        let preuve = self
            .identite
            .signer(&synchro::message_preuve(contexte_serveur, contexte_moi, horodatage));
        let mut connus: Vec<String> = self
            .depot
            .posts(usize::MAX)?
            .iter()
            .filter(|p| p.contenu.auteur == auteur)
            .map(|p| p.id())
            .collect();
        // Removed or to edit by a jury: not asked again.
        connus.extend(self.racines_jugees()?);
        Ok(Demande {
            demandeur: self.cle(),
            horodatage,
            preuve,
            auteur,
            connus,
            messages_depuis: self.dernier_message_de(&auteur)?,
            enveloppes: self.enveloppes_a_deposer()?,
            attestations_connues: self.empreinte_attestations(&auteur)?,
            attestations_de: self.attestations_a_demander(&auteur)?,
            decisions_connues: self.decisions_connues()?,
            refuses: self.refuses_de(&auteur)?,
            courrier_recu: self.courrier_recu()?,
        })
    }

    pub fn repondre(&self, demande: &Demande, contexte_moi: &[u8], contexte_demandeur: &[u8]) -> Reponse {
        synchro::repondre(self, demande, contexte_moi, contexte_demandeur)
    }

    /// Like `repondre`, and also takes the sealed envelopes the requester hands over (to open
    /// them, or to carry them to one of my contacts). Transports call this one.
    pub fn servir(&mut self, demande: &Demande, contexte_moi: &[u8], contexte_demandeur: &[u8]) -> Reponse {
        let reponse = self.repondre(demande, contexte_moi, contexte_demandeur);
        if matches!(reponse, Reponse::Contenu { .. }) {
            let _ = self.deposer_enveloppes(&demande.demandeur, demande.enveloppes.clone());
        }
        reponse
    }

    /// Integrates the response from the device that serves `auteur`. Everything is verified.
    /// What the manifest no longer mentions is erased; my relays follow.
    pub fn integrer(&mut self, auteur: CleAuteur, reponse: Reponse) -> Resultat<Bilan> {
        let (
            manifeste,
            posts,
            parrainages,
            messages,
            position,
            bulletins,
            appareils,
            resultats,
            rencontres,
            attestations,
            attestations_tiers,
            decisions,
            contestations,
            courrier,
            refus,
            enveloppes,
        ) = match reponse {
            Reponse::Contenu {
                manifeste,
                posts,
                parrainages,
                messages,
                position,
                bulletins,
                appareils,
                resultats,
                rencontres,
                attestations,
                attestations_tiers,
                decisions,
                contestations,
                courrier,
                refus,
                enveloppes,
            } => (
                manifeste,
                posts,
                parrainages,
                messages,
                position,
                bulletins,
                appareils,
                resultats,
                rencontres,
                attestations,
                attestations_tiers,
                decisions,
                contestations,
                courrier,
                refus,
                enveloppes,
            ),
            Reponse::Refus(raison) => return Err(Erreur::Refus(raison)),
        };
        let Some(mut contact) = self.depot.contact(&auteur)? else {
            return Err(Erreur::AuteurInconnu);
        };
        let m = &manifeste.contenu;
        if m.auteur != auteur || m.destinataire != self.cle() || manifeste.verifier().is_err() {
            return Err(Erreur::SignatureInvalide);
        }
        // An oversized answer is refused as a whole (security brief P2): an honest device
        // never sends more than these limits.
        {
            use crate::limites::*;
            if m.entrees.len() > MANIFESTE_ENTREES_MAX
                || posts.len() > SYNCHRO_POSTS_MAX
                || messages.len() > SYNCHRO_MESSAGES_MAX
                || bulletins.len() > SYNCHRO_BULLETINS_MAX
                || resultats.len() > SYNCHRO_RESULTATS_MAX
                || parrainages.len() > SYNCHRO_PARRAINAGES_MAX
                || rencontres.len() > SYNCHRO_RENCONTRES_MAX
                || enveloppes.len() > SYNCHRO_ENVELOPPES_MAX
                || attestations_tiers.len() > SYNCHRO_ATTESTATIONS_TIERS_MAX
                || decisions.len() > SYNCHRO_DECISIONS_MAX
                || contestations.len() > SYNCHRO_DECISIONS_MAX
                || courrier.len() > SYNCHRO_COURRIER_MAX
                || courrier.iter().map(|c| c.octets()).sum::<usize>() > SYNCHRO_COURRIER_MAX_OCTETS
                || refus.len() > SYNCHRO_REFUS_MAX
            {
                return Err(Erreur::Refus("réponse de synchronisation trop volumineuse".into()));
            }
        }
        if self
            .depot
            .manifeste(&auteur)?
            .is_some_and(|ancien| ancien.contenu.horodatage > m.horodatage)
        {
            return Ok(Bilan::default()); // response older than what we already know
        }
        self.depot.enregistrer_manifeste(&manifeste)?;
        let valides: Vec<Parrainage> = parrainages
            .into_iter()
            .filter(|p| p.contenu.filleul == auteur && p.verifier().is_ok())
            .collect();
        if !valides.is_empty() {
            contact.parrainages = valides;
        }
        contact.en_pause = !m.profil_actif;
        // A meeting signed by both of us (two-scan fallback: my half countersigned meanwhile).
        let moi = self.cle();
        let mut rencontre_recue = false;
        if let Some(r) = rencontres
            .into_iter()
            .filter(|r| r.entre(&moi, &auteur) && r.verifier().is_ok())
            .max_by_key(|r| r.horodatage())
        {
            if contact.rencontre.as_ref().is_none_or(|ancienne| ancienne.horodatage() < r.horodatage()) {
                contact.rencontre = Some(r);
                contact.rencontre_en_vrai = true;
                rencontre_recue = true;
            }
        }
        self.depot.enregistrer_contact(&contact)?;
        if rencontre_recue {
            self.oublier_attente(&auteur)?;
        }
        let bilan_messages = self.recevoir_messages(&auteur, messages)?;
        self.recevoir_position(&auteur, position)?;
        self.recevoir_appareils(&auteur, appareils)?;

        // Evidence (P0-5): the author's own bundle, and bundles of people around them or of
        // the roots of advanced publications they relay.
        if let Some(a) = attestations.filter(|a| a.auteur == auteur) {
            self.recevoir_attestations(a)?;
        }
        if !attestations_tiers.is_empty() {
            let graphe = self.graphe()?;
            for a in attestations_tiers {
                let attendue = posts.iter().any(|p| p.racine().contenu.auteur == a.auteur)
                    || !graphe.voisins(&a.auteur).is_empty();
                if attendue && !self.est_contact(&a.auteur)? {
                    self.recevoir_attestations(a)?;
                }
            }
        }
        let mut bilan = Bilan {
            messages: bilan_messages,
            ..Bilan::default()
        };
        // Jury (P1-1): decisions and contestations, then sealed mail.
        for d in decisions {
            if self.recevoir_decision(d)? {
                bilan.decisions += 1;
            }
        }
        for c in contestations {
            self.recevoir_contestation(c)?;
        }
        self.recevoir_courrier(&auteur, courrier)?;
        self.recevoir_refus(&auteur, refus)?;

        for post in posts {
            if post.contenu.auteur != auteur || !manifeste.contient(&post.id()) || post.verifier().is_err() {
                bilan.rejetes += 1;
                continue;
            }
            match self.controler_post(&post)? {
                Controle::Accepte => {}
                Controle::Refuse => {
                    bilan.rejetes += 1;
                    continue;
                }
                Controle::RefusePalier => {
                    bilan.rejetes += 1;
                    bilan.rejetes_palier += 1;
                    self.noter_refus(&auteur, &post.id())?;
                    continue;
                }
            }
            if self.depot.inserer_post(&post)? {
                bilan.nouveaux += 1;
                if post.contenu.horodatage + crate::limites::ACTIVITE_FRAICHEUR_MS >= maintenant_ms() {
                    self.noter_activite(&auteur)?;
                }
            }
        }
        for post in self.depot.posts(usize::MAX)? {
            if post.contenu.auteur == auteur && !manifeste.contient(&post.id()) {
                self.depot.supprimer_post(&post.id())?;
                bilan.retires += 1;
            }
        }
        if bilan.retires > 0 || bilan.nouveaux > 0 {
            self.maintenir_relais()?;
        }
        // After the posts: a ballot is kept only if its votation is known.
        bilan.bulletins = self.recevoir_bulletins(&auteur, bulletins)?;
        self.recevoir_resultats(&auteur, resultats)?;
        bilan.enveloppes = self.recevoir_enveloppes(enveloppes, Some(auteur))?.len();
        self.entretenir_jury()?;
        Ok(bilan)
    }

    /// My relays follow their original: if it was edited, I relay the new
    /// version; if it has disappeared (removed, suspended, expired, author restricted), my relay disappears.
    /// Returns the number of relays removed or updated.
    pub fn maintenir_relais(&mut self) -> Resultat<usize> {
        let mut changes = 0;
        for relais in self.mes_posts()? {
            let Some(original) = &relais.contenu.relais_de else {
                continue;
            };
            let id_original = original.id();
            if self.depot.post(&id_original)?.is_some() {
                continue;
            }
            let id_relais = relais.id();
            let statut = self.depot.statut(&id_relais)?.unwrap_or(Statut::Actif);
            self.depot.supprimer_post(&id_relais)?;
            self.depot.definir_statut(&id_relais, None)?;
            changes += 1;
            if let Some(nouvelle) = self.derniere_version(&id_original)? {
                if let Ok(r) = Post::relayer(
                    &self.identite,
                    self.prochaine_sequence()?,
                    &nouvelle,
                    &relais.contenu.texte,
                    Some(id_relais),
                ) {
                    self.enregistrer_le_mien(&r, statut)?;
                }
            }
        }
        Ok(changes)
    }

    /// Latest known version of a post that has been edited (following `remplace`).
    pub(crate) fn derniere_version(&self, id: &str) -> Resultat<Option<Post>> {
        let tous = self.depot.posts(usize::MAX)?;
        let mut courant = id.to_string();
        let mut trouve = None;
        while let Some(suivant) = tous
            .iter()
            .find(|p| p.contenu.remplace.as_deref() == Some(courant.as_str()))
        {
            courant = suivant.id();
            trouve = Some(suivant.clone());
        }
        Ok(trouve)
    }

    // --- Same-owner devices and hosting ---

    /// Working copy to entrust to a community relay for `duree_ms`,
    /// with an already-signed manifest for each contact.
    pub fn preparer_hebergement(&self, duree_ms: u64) -> Resultat<Hebergement> {
        let restreints = self.liste(Liste::Restreints)?;
        let mut manifestes = std::collections::BTreeMap::new();
        for contact in self.contacts()? {
            manifestes.insert(
                contact.cle,
                self.manifeste_pour(&contact.cle, restreints.contains(&contact.cle))?,
            );
        }
        let mut posts = Vec::new();
        for post in self.mes_posts()? {
            if manifestes.values().any(|m| m.contient(&post.id())) {
                posts.push(post);
            }
        }
        Ok(Hebergement {
            proprietaire: self.cle(),
            nom: self.identite.nom.clone(),
            manifestes,
            posts,
            parrainages: self.parrainages_recus()?,
            expire_le: maintenant_ms() + duree_ms,
        })
    }
}

impl Source for Compte {
    fn proprietaire(&self) -> CleAuteur {
        self.cle()
    }

    fn acces(&self, demandeur: &CleAuteur) -> Resultat<Acces> {
        if !self.est_contact(demandeur)? {
            return Ok(Acces::Refuse("vous n'êtes pas dans mes contacts"));
        }
        if self.depot.liste(Liste::Restreints)?.contains(demandeur) {
            return Ok(Acces::Muet);
        }
        Ok(Acces::Autorise)
    }

    fn manifeste_pour(&self, demandeur: &CleAuteur, muet: bool) -> Resultat<Manifeste> {
        Compte::manifeste_pour(self, demandeur, muet)
    }

    fn post(&self, id: &str) -> Resultat<Option<Post>> {
        Ok(self.depot.post(id)?.filter(|p| p.contenu.auteur == self.cle()))
    }

    fn parrainages(&self) -> Resultat<Vec<Parrainage>> {
        self.depot.parrainages_recus()
    }

    fn messages_pour(&self, demandeur: &CleAuteur, depuis: u64) -> Resultat<Vec<crate::MessageDirect>> {
        Compte::messages_pour(self, demandeur, depuis)
    }

    fn position_pour(&self, demandeur: &CleAuteur) -> Resultat<Option<crate::Position>> {
        Compte::position_pour(self, demandeur)
    }

    fn bulletins_pour(&self, demandeur: &CleAuteur) -> Resultat<Vec<crate::Bulletin>> {
        Compte::bulletins_pour(self, demandeur)
    }

    fn appareils(&self) -> Resultat<Option<crate::AppareilsSignes>> {
        self.mes_appareils()
    }

    fn resultats_pour(&self, demandeur: &CleAuteur) -> Resultat<Vec<crate::publications::ResultatSigne>> {
        Compte::resultats_pour(self, demandeur)
    }

    fn enveloppes_pour(&self, demandeur: &CleAuteur) -> Resultat<Vec<crate::Enveloppe>> {
        Compte::enveloppes_pour(self, demandeur)
    }

    fn rencontres_pour(&self, demandeur: &CleAuteur) -> Resultat<Vec<crate::Rencontre>> {
        Ok(self.depot.contact(demandeur)?.and_then(|c| c.rencontre).into_iter().collect())
    }

    fn attestations(&self) -> Resultat<Option<crate::Attestations>> {
        Ok(Some(self.mes_attestations()?))
    }

    fn attestations_tiers(&self, posts: &[Post], demandees: &[CleAuteur]) -> Resultat<Vec<crate::Attestations>> {
        let moi = self.cle();
        let mut liste: Vec<crate::Attestations> = vec![];
        // Roots of the advanced publications I relay (P0-5): without them, refused.
        for p in posts {
            let racine = p.racine();
            let cle = racine.contenu.auteur;
            if liste.len() >= 4 || cle == moi || racine.contenu.genre.avance().is_none() {
                continue;
            }
            if !liste.iter().any(|a| a.auteur == cle) {
                if let Some((a, _)) = self.attestations_de(&cle)? {
                    liste.push(a);
                }
            }
        }
        for cle in demandees {
            if liste.len() >= crate::limites::SYNCHRO_ATTESTATIONS_TIERS_MAX {
                break;
            }
            if *cle != moi && !liste.iter().any(|a| a.auteur == *cle) {
                if let Some((a, _)) = self.attestations_de(cle)? {
                    liste.push(a);
                }
            }
        }
        Ok(liste)
    }

    fn decisions_pour(&self, connues: &[[u8; 8]]) -> Resultat<(Vec<crate::Decision>, Vec<crate::jury::Contestation>)> {
        self.decisions_a_transmettre(connues)
    }

    fn courrier_pour(&self, demandeur: &CleAuteur, recus: &[[u8; 16]]) -> Resultat<Vec<crate::courrier::Courrier>> {
        self.courrier_a_remettre(demandeur, recus)
    }

    fn refus_pour(&self, demandeur: &CleAuteur) -> Resultat<Vec<String>> {
        self.refuses_de(demandeur)
    }
}

/// What `Compte::controler_post` decides for a received post.
pub(crate) enum Controle {
    Accepte,
    Refuse,
    /// Refused because of the author's observed tier or quota.
    RefusePalier,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::depot::StockageMemoire;
    use crate::horloge::regler_heure_simulee;
    use crate::limites::DUREE_VIE_MS;

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap()
    }

    fn compte_a(nom: &str, lat: f64, lon: f64) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, lat, lon).unwrap()
    }

    fn rencontre(a: &mut Compte, b: &mut Compte) {
        crate::rencontre::se_rencontrer(a, b).unwrap();
    }

    fn synchro(lecteur: &mut Compte, auteur: &Compte) -> Resultat<Bilan> {
        let demande = lecteur.demande(auteur.cle(), b"serveur", b"client")?;
        let reponse = auteur.repondre(&demande, b"serveur", b"client");
        lecteur.integrer(auteur.cle(), reponse)
    }

    fn textes(c: &Compte) -> Vec<String> {
        c.fil(50)
            .unwrap()
            .iter()
            .map(|p| p.racine().contenu.texte.clone())
            .collect()
    }

    #[test]
    fn deux_comptes_echangent_des_posts() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        alice
            .publier("Marché demain à 9 h", None, true, Audience::tous())
            .unwrap();
        assert!(synchro(&mut bob, &alice).is_err(), "not contacts yet");
        rencontre(&mut alice, &mut bob);
        assert_eq!(synchro(&mut bob, &alice).unwrap().nouveaux, 1);
        assert_eq!(synchro(&mut bob, &alice).unwrap().nouveaux, 0, "nothing new");
        assert_eq!(textes(&bob), vec!["Marché demain à 9 h"]);
    }

    #[test]
    fn restreindre_efface_ce_qui_a_deja_ete_recu() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        alice.publier("Bonjour à tous", None, true, Audience::tous()).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert_eq!(textes(&bob).len(), 1);
        alice.restreindre(&bob.cle(), true).unwrap();
        let bilan = synchro(&mut bob, &alice).unwrap();
        assert_eq!(bilan.retires, 1);
        assert!(textes(&bob).is_empty(), "the post already received disappears");
        alice.restreindre(&bob.cle(), false).unwrap();
        assert_eq!(
            synchro(&mut bob, &alice).unwrap().nouveaux,
            1,
            "and comes back if the restriction is lifted"
        );
    }

    #[test]
    fn modifier_suspendre_et_pause() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        let post = alice
            .publier("Vélo à vendre, 80 francs", None, true, Audience::tous())
            .unwrap();
        synchro(&mut bob, &alice).unwrap();
        let nouveau = alice.modifier(&post.id(), "Vélo à vendre, 60 francs", None).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert_eq!(textes(&bob), vec!["Vélo à vendre, 60 francs"]);
        alice.suspendre(&nouveau.id(), true).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert!(textes(&bob).is_empty());
        alice.suspendre(&nouveau.id(), false).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert_eq!(textes(&bob).len(), 1);
        alice.mettre_en_pause(true).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert!(textes(&bob).is_empty());
        assert!(bob.contact(&alice.cle()).unwrap().unwrap().en_pause);
        alice.mettre_en_pause(false).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert_eq!(textes(&bob).len(), 1);
    }

    #[test]
    fn les_relais_suivent_l_original() {
        let (mut alice, mut bob, mut carole) = (compte("Alice"), compte("Bob"), compte("Carole"));
        rencontre(&mut alice, &mut bob);
        rencontre(&mut bob, &mut carole);
        let original = alice
            .publier("Vide-grenier samedi", None, true, Audience::tous())
            .unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert_eq!(
            synchro(&mut carole, &bob).unwrap().nouveaux,
            0,
            "Carole does not know Alice"
        );
        bob.relayer(&original, "Ça peut intéresser").unwrap();
        synchro(&mut carole, &bob).unwrap();
        assert_eq!(
            carole.confiance(&carole.fil(1).unwrap()[0]).unwrap().lien,
            Lien::ConnuVia("Bob".into())
        );
        // Alice edits: Bob's relay updates, Carole sees the new version.
        alice
            .modifier(&original.id(), "Vide-grenier samedi ET dimanche", None)
            .unwrap();
        synchro(&mut bob, &alice).unwrap();
        synchro(&mut carole, &bob).unwrap();
        assert_eq!(textes(&carole), vec!["Vide-grenier samedi ET dimanche"]);
        // Alice suspends: the relay disappears for Bob, then for Carole.
        let id = alice.mes_posts().unwrap()[0].id();
        alice.suspendre(&id, true).unwrap();
        synchro(&mut bob, &alice).unwrap();
        synchro(&mut carole, &bob).unwrap();
        assert!(textes(&carole).is_empty());
        assert!(bob.mes_posts().unwrap().is_empty(), "Bob's relay has disappeared");
    }

    #[test]
    fn audience_par_groupe_niveau_et_rayon() {
        let mut alice = compte_a("Alice", 46.5197, 6.6323); // Lausanne
        let mut hugo = compte_a("Hugo", 46.7785, 6.6410); // Yverdon, brother
        let mut bob = compte_a("Bob", 46.5130, 6.6290); // Lausanne
        let mut farid = compte_a("Farid", 46.5110, 6.4980); // Morges
        for autre in [&mut hugo, &mut bob, &mut farid] {
            rencontre(&mut alice, autre);
        }
        alice.classer(&hugo.cle(), Some(Groupe::Famille), 1).unwrap();
        alice.classer(&farid.cle(), Some(Groupe::Pro), 2).unwrap();
        alice
            .publier(
                "Repas de famille dimanche",
                None,
                false,
                Audience::cercle(Groupe::Famille, 1),
            )
            .unwrap();
        alice
            .publier("Qui a une perceuse ?", None, true, Audience::rayon(5))
            .unwrap();
        alice
            .publier("Réunion projet lundi", None, false, Audience::cercle(Groupe::Pro, 3))
            .unwrap();
        for lecteur in [&mut hugo, &mut bob, &mut farid] {
            synchro(lecteur, &alice).unwrap();
        }
        assert_eq!(textes(&hugo), vec!["Repas de famille dimanche"]);
        assert_eq!(textes(&bob), vec!["Qui a une perceuse ?"]);
        assert_eq!(textes(&farid), vec!["Réunion projet lundi"]);
        assert!(
            !hugo.fil(1).unwrap()[0].contenu.relayable,
            "reserved for family, relay not allowed here"
        );
    }

    #[test]
    fn un_post_local_reste_local_meme_relaye() {
        let mut alice = compte_a("Alice", 46.5197, 6.6323);
        let mut bob = compte_a("Bob", 46.5130, 6.6290);
        let mut emma = compte_a("Emma", 46.5100, 6.6620); // Pully
        let mut farid = compte_a("Farid", 46.5110, 6.4980); // Morges
        rencontre(&mut alice, &mut bob);
        rencontre(&mut bob, &mut emma);
        rencontre(&mut bob, &mut farid);
        let p = alice
            .publier("Perdu chat roux, quartier gare", None, true, Audience::rayon(5))
            .unwrap();
        synchro(&mut bob, &alice).unwrap();
        bob.relayer(&p, "").unwrap();
        synchro(&mut emma, &bob).unwrap();
        synchro(&mut farid, &bob).unwrap();
        assert_eq!(textes(&emma).len(), 1, "Pully is within 5 km");
        assert!(textes(&farid).is_empty(), "Morges is too far, even via a relay");
    }

    #[test]
    fn les_posts_expirent_sauf_en_vitrine_et_sortir_de_vitrine_compte() {
        let debut = 1_800_000_000_000;
        regler_heure_simulee(Some(debut));
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        alice
            .publier("Qui a vu mon chat ?", None, true, Audience::tous())
            .unwrap();
        let garde = alice
            .publier("Mes plus belles photos du lac", None, true, Audience::tous())
            .unwrap();
        alice.basculer_vitrine(&garde.id()).unwrap();
        synchro(&mut bob, &alice).unwrap();
        regler_heure_simulee(Some(debut + DUREE_VIE_MS + 1000));
        alice.purger().unwrap();
        synchro(&mut bob, &alice).unwrap();
        bob.purger().unwrap();
        assert_eq!(textes(&bob), vec!["Mes plus belles photos du lac"]);
        // Removed from the showcase: already too old, it disappears everywhere.
        alice.basculer_vitrine(&garde.id()).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert!(textes(&bob).is_empty());
        regler_heure_simulee(None);
    }

    #[test]
    fn parrainages_multiples_visibles() {
        let (mut alice, mut bob, mut emma, mut carole) =
            (compte("Alice"), compte("Bob"), compte("Emma"), compte("Carole"));
        rencontre(&mut alice, &mut bob);
        rencontre(&mut emma, &mut bob);
        let inv = bob.invitation_brute(None).unwrap();
        let p1 = alice.parrainer(&inv).unwrap();
        let p2 = emma.parrainer(&inv).unwrap();
        bob.recevoir_parrainage(&p1).unwrap();
        bob.recevoir_parrainage(&p2).unwrap();
        rencontre(&mut bob, &mut carole);
        let post = bob.publier("Cours de guitare", None, true, Audience::tous()).unwrap();
        // Sponsorships come with the first sync.
        synchro(&mut carole, &bob).unwrap();
        assert_eq!(
            carole.confiance(&post).unwrap().parrains,
            vec!["Alice".to_string(), "Emma".to_string()]
        );
    }

    #[test]
    fn noeud_perso_sert_quand_le_telephone_dort() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        let mut noeud = Compte::avec_identite(Box::new(StockageMemoire::nouveau()), alice.identite().clone()).unwrap();
        alice.publier("Je vends un vélo", None, true, Audience::tous()).unwrap();
        noeud.repliquer_depuis(&alice).unwrap();
        assert_eq!(synchro(&mut bob, &noeud).unwrap().nouveaux, 1);
        // A deletion on the phone propagates to the node, without resurrection.
        let id = alice.mes_posts().unwrap()[0].id();
        alice.retirer(&id).unwrap();
        noeud.repliquer_depuis(&alice).unwrap();
        synchro(&mut bob, &noeud).unwrap();
        assert!(textes(&bob).is_empty());
    }

    #[test]
    fn sujets_vers_l_exterieur_volontairement() {
        let (mut alice, mut bob, mut zoe, mut tom) = (compte("Alice"), compte("Bob"), compte("Zoé"), compte("Tom"));
        rencontre(&mut alice, &mut zoe);
        let inv = zoe.invitation_brute(None).unwrap();
        let p = alice.parrainer(&inv).unwrap();
        zoe.recevoir_parrainage(&p).unwrap();
        // Zoé publishes on #rust; Tom is sponsored by no one.
        zoe.publier(
            "Qui code en #Rust à Lausanne ?",
            None,
            true,
            Audience::sujets(&["rust"]),
        )
        .unwrap();
        tom.publier("Spam #rust", None, true, Audience::sujets(&["rust"]))
            .unwrap();
        // Bob does not follow #rust yet: nothing.
        assert_eq!(
            bob.integrer_sujet("rust", zoe.cle(), zoe.publications_sujet("rust").unwrap())
                .unwrap()
                .nouveaux,
            0
        );
        bob.suivre("#Rust", true).unwrap();
        assert_eq!(
            bob.integrer_sujet("rust", zoe.cle(), zoe.publications_sujet("rust").unwrap())
                .unwrap()
                .nouveaux,
            1
        );
        assert_eq!(
            bob.integrer_sujet("rust", tom.cle(), tom.publications_sujet("rust").unwrap())
                .unwrap()
                .rejetes,
            1,
            "author not sponsored"
        );
        let post = bob.fil(5).unwrap()[0].clone();
        let c = bob.confiance(&post).unwrap();
        assert_eq!(c.lien, Lien::ViaSujet("rust".into()));
        assert_eq!(c.parrains, vec!["Alice".to_string()]);
        // Getting acquainted: online contact, but no sponsorship possible.
        bob.ajouter_contact_en_ligne(&zoe.invitation_brute(None).unwrap())
            .unwrap();
        assert!(!bob.contact(&zoe.cle()).unwrap().unwrap().rencontre_en_vrai);
        assert!(bob.parrainer(&zoe.invitation_brute(None).unwrap()).is_err());
        // Unfollow: the posts from strangers received through this topic disappear.
        let mut carl = compte("Carl");
        carl.suivre("rust", true).unwrap();
        carl.integrer_sujet("rust", zoe.cle(), zoe.publications_sujet("rust").unwrap())
            .unwrap();
        carl.suivre("rust", false).unwrap();
        assert!(carl.fil(5).unwrap().is_empty());
    }

    #[test]
    fn hebergement_temporaire() {
        let debut = 1_900_000_000_000;
        regler_heure_simulee(Some(debut));
        let (mut carole, mut bob) = (compte("Carole"), compte("Bob"));
        rencontre(&mut carole, &mut bob);
        carole
            .publier("Nouvelle dans le quartier !", None, true, Audience::tous())
            .unwrap();
        let hebergement = carole.preparer_hebergement(Hebergement::duree_depart()).unwrap();
        let demande = bob.demande(carole.cle(), b"relais", b"bob").unwrap();
        let reponse = synchro::repondre(&hebergement, &demande, b"relais", b"bob");
        assert_eq!(bob.integrer(carole.cle(), reponse).unwrap().nouveaux, 1);
        regler_heure_simulee(Some(debut + Hebergement::duree_depart() + 1));
        assert!(!hebergement.actif());
        regler_heure_simulee(None);
    }

    // --- Security brief P0-1 and P0-2: sponsorship cannot manufacture trust ---

    #[test]
    fn parrainer_exige_un_contact_rencontre_en_vrai() {
        let (mut alice, mut bob, inconnu) = (compte("Alice"), compte("Bob"), compte("Inconnu"));
        let inv = inconnu.invitation_brute(None).unwrap();
        assert!(alice.parrainer(&inv).is_err(), "not a contact at all");
        alice.ajouter_contact_en_ligne(&inv).unwrap();
        assert!(alice.parrainer(&inv).is_err(), "known online only");
        assert_eq!(alice.score().unwrap().points, 0);
        rencontre(&mut alice, &mut bob);
        alice.parrainer(&bob.invitation_brute(None).unwrap()).unwrap();
        assert_eq!(alice.score().unwrap().points, 10);
    }

    /// A sponsorship carrying the meeting of other people is refused on reception.
    #[test]
    fn parrainage_avec_une_rencontre_etrangere_refuse() {
        let (mut alice, mut bob, mut carole) = (compte("Alice"), compte("Bob"), compte("Carole"));
        rencontre(&mut alice, &mut bob);
        rencontre(&mut alice, &mut carole);
        let mut p = alice.parrainer(&bob.invitation_brute(None).unwrap()).unwrap();
        p.rencontre = alice.contact(&carole.cle()).unwrap().unwrap().rencontre.unwrap();
        assert!(bob.recevoir_parrainage(&p).is_err());
        assert!(bob.parrainages_recus().unwrap().is_empty());
    }

    #[test]
    fn parrainage_par_une_cle_jetable_ne_rapporte_rien() {

        let mut alice = compte("Alice");
        for i in 0..10 {
            let mut jetable = compte(&format!("Jetable {i}"));
            rencontre(&mut jetable, &mut alice);
            // The disposable key "met" Alice, but Alice never met it.
            alice.retirer_contact(&jetable.cle()).unwrap();
            let p = jetable.parrainer(&alice.invitation_brute(None).unwrap()).unwrap();
            alice.recevoir_parrainage(&p).unwrap();
        }
        assert_eq!(alice.parrainages_recus().unwrap().len(), 10, "still valid and shown");
        assert_eq!(alice.score().unwrap().points, 0, "but worth nothing");
    }

    #[test]
    fn reparrainer_la_meme_personne_ne_rapporte_qu_une_fois() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        for _ in 0..5 {
            parrainer(&mut alice, &mut bob);
        }
        assert_eq!(alice.score().unwrap().points, 10);
        assert_eq!(bob.score().unwrap().points, 5);
    }

    #[test]
    fn parrainages_comptes_plafonnes_par_periode() {
        use crate::limites::{PARRAINAGES_COMPTES_PAR_PERIODE, PERIODE_PARRAINAGE_MS};
        let debut = 1_900_000_000_000;
        regler_heure_simulee(Some(debut));
        let mut alice = compte("Alice");
        let mut filleuls: Vec<Compte> = (0..6).map(|i| compte(&format!("Filleul {i}"))).collect();
        for f in filleuls.iter_mut() {
            rencontre(&mut alice, f);
        }
        for f in filleuls.iter_mut().take(5) {
            parrainer(&mut alice, f);
        }
        assert_eq!(
            alice.score().unwrap().points,
            10 * PARRAINAGES_COMPTES_PAR_PERIODE as i64
        );
        // The next period counts again.
        regler_heure_simulee(Some(debut + PERIODE_PARRAINAGE_MS + 1));
        parrainer(&mut alice, &mut filleuls[5]);
        assert_eq!(
            alice.score().unwrap().points,
            10 * (PARRAINAGES_COMPTES_PAR_PERIODE as i64 + 1)
        );
        regler_heure_simulee(None);
    }

    #[test]
    fn anneau_dense_rendement_decroissant() {
        // Alice and Bob already share two sponsors: vouching for each other is worth less.
        let (mut alice, mut bob, mut emma, mut hugo) = (compte("Alice"), compte("Bob"), compte("Emma"), compte("Hugo"));
        for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3)] {
            let mut v = [&mut alice, &mut bob, &mut emma, &mut hugo];
            let (x, y) = v.split_at_mut(b);
            rencontre(x[a], y[0]);
        }
        for f in [&mut alice, &mut bob] {
            parrainer(&mut emma, f);
            parrainer(&mut hugo, f);
        }
        let avant = alice.score().unwrap().points;
        parrainer(&mut alice, &mut bob);
        assert_eq!(
            alice.score().unwrap().points - avant,
            10 / 3,
            "two shared sponsors: a third"
        );
    }

    /// Security brief P2: an oversized sync answer is refused as a whole.
    #[test]
    fn reponse_trop_volumineuse_refusee() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        let demande = bob.demande(alice.cle(), b"s", b"c").unwrap();
        let mut reponse = alice.repondre(&demande, b"s", b"c");
        if let Reponse::Contenu { parrainages, .. } = &mut reponse {
            let inv = alice.invitation_brute(None).unwrap();
            let mut emma = compte("Emma");
            rencontre(&mut emma, &mut alice);
            let p = emma.parrainer(&inv).unwrap();
            parrainages.extend(std::iter::repeat_n(p, crate::limites::SYNCHRO_PARRAINAGES_MAX + 1));
        }
        assert!(bob.integrer(alice.cle(), reponse).is_err());
    }

    /// Security brief P2 (until real fuzzing): decoding untrusted bytes never panics.
    #[test]
    fn decodage_d_octets_quelconques_sans_panique() {
        let mut graine: u64 = 0x5eed;
        let mut octet = || {
            graine ^= graine << 13;
            graine ^= graine >> 7;
            graine ^= graine << 17;
            graine as u8
        };
        for taille in [0usize, 1, 7, 32, 100, 1000] {
            for _ in 0..300 {
                let b: Vec<u8> = (0..taille).map(|_| octet()).collect();
                let texte = String::from_utf8_lossy(&b).to_string();
                let _ = crate::Invitation::decoder(&format!("inv1{texte}"));
                let _ = postcard::from_bytes::<Reponse>(&b);
                let _ = postcard::from_bytes::<crate::Demande>(&b);
                let _ = postcard::from_bytes::<crate::OrdreSigne>(&b);
                let _ = crate::DemandeLiaison::decoder(&texte);
                let _ = crate::media::preparer(&b);
                let _ = Compte::lire_sauvegarde(&b, "tilleul en fleur");
            }
        }
    }

    fn parrainer(parrain: &mut Compte, filleul: &mut Compte) {
        let inv = filleul.invitation_brute(None).unwrap();
        let p = parrain.parrainer(&inv).unwrap();
        filleul.recevoir_parrainage(&p).unwrap();
    }

    #[test]
    fn post_de_groupe_relayable_par_les_proches() {
        let (mut alice, mut hugo, mut lea) = (compte("Alice"), compte("Hugo"), compte("Léa"));
        rencontre(&mut alice, &mut hugo);
        rencontre(&mut hugo, &mut lea);
        alice.classer(&hugo.cle(), Some(Groupe::Famille), 1).unwrap();
        alice
            .publier(
                "Mon fils cherche un apprentissage",
                None,
                true,
                Audience::cercle(Groupe::Famille, 1),
            )
            .unwrap();
        synchro(&mut hugo, &alice).unwrap();
        let post = hugo.fil(1).unwrap()[0].clone();
        hugo.relayer(&post, "Vous connaissez quelqu'un ?").unwrap();
        synchro(&mut lea, &hugo).unwrap();
        assert_eq!(textes(&lea), vec!["Mon fils cherche un apprentissage"]);
        assert_eq!(
            lea.confiance(&lea.fil(1).unwrap()[0]).unwrap().lien,
            Lien::ConnuVia("Hugo".into())
        );
    }

    #[test]
    fn quartier_comme_un_hashtag() {
        let mut alice = compte_a("Alice", 46.5197, 6.6323); // Lausanne
        let mut bob = compte_a("Bob", 46.5130, 6.6290); // Lausanne, sponsor
        let mut voisin = compte_a("Voisin", 46.5250, 6.6400); // Lausanne, stranger
        let mut loin = compte_a("Loin", 46.7785, 6.6410); // Yverdon
        rencontre(&mut alice, &mut bob);
        parrainer(&mut bob, &mut alice);
        let p = alice
            .publier("Vide-grenier rue du Midi samedi", None, true, Audience::rayon(5))
            .unwrap();
        alice.basculer_vitrine(&p.id()).unwrap();
        alice
            .publier("Pour la famille", None, true, Audience::cercle(Groupe::Famille, 1))
            .unwrap();
        let publications = alice.publications(&crate::Canal::Quartier).unwrap();
        assert_eq!(
            publications.len(),
            1,
            "only the \"around me\" post goes to the neighbourhood"
        );
        // Not registered: nothing. Registered: received, marked "neighbour".
        assert_eq!(
            voisin
                .integrer_canal(&crate::Canal::Quartier, alice.cle(), publications.clone())
                .unwrap()
                .nouveaux,
            0
        );
        voisin.suivre_quartier(Some(5)).unwrap();
        assert_eq!(
            voisin
                .integrer_canal(&crate::Canal::Quartier, alice.cle(), publications.clone())
                .unwrap()
                .nouveaux,
            1
        );
        let recu = voisin.fil(1).unwrap()[0].clone();
        assert_eq!(voisin.confiance(&recu).unwrap().lien, Lien::ViaQuartier);
        // Their showcase appears in the neighbour's central street.
        let rue = voisin.rue_centrale().unwrap();
        assert_eq!(rue.len(), 1);
        assert_eq!(rue[0].nom, "Alice");
        assert!(!rue[0].contact);
        // Too far: refused even when registered.
        loin.suivre_quartier(Some(20)).unwrap();
        assert_eq!(
            loin.integrer_canal(&crate::Canal::Quartier, alice.cle(), publications)
                .unwrap()
                .rejetes,
            1
        );
        // Unregistering erases what had come through the neighbourhood.
        voisin.suivre_quartier(None).unwrap();
        assert!(voisin.fil(5).unwrap().is_empty());
    }

    #[test]
    fn vitrine_d_un_contact() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        let p = alice.publier("Mes confitures", None, true, Audience::tous()).unwrap();
        alice.publier("Il pleut", None, true, Audience::tous()).unwrap();
        alice.basculer_vitrine(&p.id()).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert_eq!(bob.posts_de(&alice.cle()).unwrap().len(), 2);
        let vitrine = bob.vitrine_de(&alice.cle()).unwrap();
        assert_eq!(vitrine.len(), 1);
        assert_eq!(vitrine[0].contenu.texte, "Mes confitures");
        assert_eq!(bob.rue_centrale().unwrap()[0].posts.len(), 1);
    }

    #[test]
    fn messages_directs() {
        let (mut alice, mut bob, mut eve) = (compte("Alice"), compte("Bob"), compte("Ève"));
        rencontre(&mut alice, &mut bob);
        rencontre(&mut alice, &mut eve);
        assert!(bob.envoyer_message(&eve.cle(), "Salut").is_err(), "not a contact");
        alice.envoyer_message(&bob.cle(), "On se voit samedi ?").unwrap();
        // Ève does not receive what is for Bob.
        assert_eq!(synchro(&mut eve, &alice).unwrap().messages, 0);
        assert_eq!(synchro(&mut bob, &alice).unwrap().messages, 1);
        assert_eq!(synchro(&mut bob, &alice).unwrap().messages, 0, "no duplicate");
        assert_eq!(bob.non_lus(&alice.cle()).unwrap(), 1);
        bob.marquer_lu(&alice.cle()).unwrap();
        assert_eq!(bob.non_lus(&alice.cle()).unwrap(), 0);
        bob.envoyer_message(&alice.cle(), "Oui, 10 h").unwrap();
        synchro(&mut alice, &bob).unwrap();
        let fil = alice.conversation(&bob.cle()).unwrap();
        assert_eq!(fil.len(), 2);
        assert_eq!(alice.conversations().unwrap()[0].contact.nom, "Bob");
        // Restricted: nothing goes out to them any more.
        alice.envoyer_message(&bob.cle(), "Encore là ?").unwrap();
        alice.restreindre(&bob.cle(), true).unwrap();
        assert_eq!(synchro(&mut bob, &alice).unwrap().messages, 0);
    }

    #[test]
    fn position_exacte_seulement_pour_la_famille() {
        let (mut alice, mut hugo, mut bob) = (compte("Alice"), compte("Hugo"), compte("Bob"));
        rencontre(&mut alice, &mut hugo);
        rencontre(&mut alice, &mut bob);
        alice.classer(&hugo.cle(), Some(Groupe::Famille), 1).unwrap();
        alice.classer(&bob.cle(), Some(Groupe::Famille), 3).unwrap();
        alice.definir_position(46.5191, 6.6336).unwrap();
        synchro(&mut hugo, &alice).unwrap();
        assert!(
            hugo.position_de(&alice.cle()).unwrap().is_none(),
            "no sharing by default"
        );
        alice.partager_position(Some(1)).unwrap();
        synchro(&mut hugo, &alice).unwrap();
        synchro(&mut bob, &alice).unwrap();
        assert_eq!(hugo.position_de(&alice.cle()).unwrap().unwrap().lat, 46.5191);
        assert!(
            bob.position_de(&alice.cle()).unwrap().is_none(),
            "family level 3 excluded"
        );
        alice.partager_position(None).unwrap();
        synchro(&mut hugo, &alice).unwrap();
        assert!(hugo.positions_famille().unwrap().is_empty(), "immediate stop");
    }

    #[test]
    fn graphe_du_reseau() {
        let (mut alice, mut bob, mut emma) = (compte("Alice"), compte("Bob"), compte("Emma"));
        rencontre(&mut alice, &mut bob);
        rencontre(&mut emma, &mut bob);
        parrainer(&mut emma, &mut bob);
        let inv = bob.invitation_brute(None).unwrap();
        alice.ajouter_invitation(&inv).unwrap();
        let r = alice.reseau().unwrap();
        assert_eq!(r.noeuds.len(), 3, "Alice, Bob, and Emma known as Bob's sponsor");
        assert!(r
            .liens
            .contains(&(emma.cle(), bob.cle(), crate::LienReseau::Parrainage)));
        assert!(r.noeuds.iter().find(|n| n.nom == "Emma").unwrap().zone.is_none());
    }

    #[test]
    fn score_plafonne_et_blocage() {
        let mut alice = compte("Alice");
        for i in 0..10 {
            alice
                .publier(&format!("Post {i}"), None, true, Audience::tous())
                .unwrap();
        }
        assert_eq!(alice.score().unwrap().points, crate::score::PLAFOND_JOUR, "daily cap");
        regler_heure_simulee(Some(maintenant_ms() + 24 * 3600 * 1000));
        alice.publier("Le lendemain", None, true, Audience::tous()).unwrap();
        assert_eq!(alice.score().unwrap().points, crate::score::PLAFOND_JOUR + 3);
        alice.sanctionner("post retiré par les parrains", 25).unwrap();
        assert!(!alice.score().unwrap().bloque());
        let s = alice.sanctionner("post retiré par les parrains", 25).unwrap();
        assert!(s.bloque());
        assert!(alice.publier("Je suis là", None, true, Audience::tous()).is_err());
        regler_heure_simulee(Some(maintenant_ms() + 8 * 24 * 3600 * 1000));
        assert_eq!(alice.score().unwrap().points, 0, "restart from zero");
        assert!(alice.publier("De retour", None, true, Audience::tous()).is_ok());
        regler_heure_simulee(None);
    }

    #[test]
    fn sauvegarde_et_restauration() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        alice.classer(&bob.cle(), Some(Groupe::Pro), 2).unwrap();
        let p = alice.publier("Ma vitrine", None, true, Audience::tous()).unwrap();
        alice.basculer_vitrine(&p.id()).unwrap();
        alice.envoyer_message(&bob.cle(), "Coucou").unwrap();
        assert!(alice.sauvegarder("court").is_err());
        let octets = alice.sauvegarder("tilleul en fleur").unwrap();
        assert!(Compte::lire_sauvegarde(&octets, "mauvaise phrase").is_err());
        let r = Compte::lire_sauvegarde(&octets, "tilleul en fleur").unwrap();
        assert_eq!((r.nom.as_str(), r.contacts, r.posts), ("Alice", 1, 1));
        let restauree = Compte::restaurer(Box::new(StockageMemoire::nouveau()), &octets, "tilleul en fleur").unwrap();
        assert_eq!(restauree.cle(), alice.cle());
        assert_eq!(
            restauree.contact(&bob.cle()).unwrap().unwrap().groupe,
            Some(Groupe::Pro)
        );
        assert_eq!(restauree.vitrine().unwrap().len(), 1);
        assert_eq!(restauree.conversation(&bob.cle()).unwrap().len(), 1);
        // Bob still recognises her: same key.
        synchro(&mut bob, &restauree).unwrap();
        assert_eq!(textes(&bob), vec!["Ma vitrine"]);
    }
}
