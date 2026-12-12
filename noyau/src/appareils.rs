//! Devices of the same owner: the phone and its personal node (`noeud perso`, e.g. a
//! Raspberry Pi at home) share the same identity, each with its own store and network key.
//!
//! - **Snapshot** (`Instantane`, phone → node): my contacts, lists, settings, posts and their
//!   statuses. The node becomes a faithful copy and serves my posts while my phone sleeps.
//! - **Collection** (`Collecte`, node → phone): what the node fetched from my contacts while
//!   my phone was asleep, as ordinary sync responses. The phone verifies them like any other.
//! - **Signed device list** (`AppareilsSignes`): the network addresses where my contacts can
//!   reach me (phone and node). Signed by me, carried by the normal sync, so contacts learn
//!   about my node without meeting again.
//!
//! Nothing here is network code: the transport (Iroh, simulation) carries these structures.

use std::collections::BTreeMap;

use ed25519_dalek::Signature;
use serde::{Deserialize, Serialize};

use crate::depot::{Contact, Liste, Statut};
use crate::synchro::Reponse;
use crate::{maintenant_ms, CleAuteur, Compte, Erreur, MessageDirect, Parrainage, Post, Resultat};

/// Settings that hold data received from others (messages, ballots, evidence bundles, jury
/// decisions, observed activity): merged, never overwritten, so the node does not lose what it
/// fetched while the phone was asleep. (Bundles, decisions and activity: the phone's copy wins
/// when both hold one.)
const PREFIXES_FUSION: [&str; 6] = ["dm:", "bulletins:", "attest:", "decision:", "contestation:", "activite:"];
/// My signed device list.
const REGLAGE_MES_APPAREILS: &str = "mes_appareils";
/// On the phone: my personal node's network address.
const REGLAGE_NOEUD_PERSO: &str = "noeud_perso";
/// A contact's signed device list.
const PREFIXE_APPAREILS: &str = "appareils_de:";
/// Maximum number of addresses in a device list (phone, node, spare).
pub const APPAREILS_MAX: usize = 4;

/// Everything the personal node needs to act as my phone. Sent phone → node.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Instantane {
    pub contacts: Vec<Contact>,
    pub parrainages_recus: Vec<Parrainage>,
    pub masques: Vec<CleAuteur>,
    pub restreints: Vec<CleAuteur>,
    pub reglages: Vec<(String, Vec<u8>)>,
    /// Identifiers of all my posts: the node erases the others.
    pub ids_mes_posts: Vec<String>,
    /// My posts the node does not have yet (all of them when unknown).
    pub mes_posts: Vec<Post>,
    pub statuts: Vec<(String, Statut)>,
}

/// What the node collected from my contacts, one ordinary sync response per contact.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Collecte {
    pub reponses: Vec<(CleAuteur, Reponse)>,
    /// Sealed envelopes for me the node received (from carriers or a mailbox): the phone
    /// opens them itself.
    pub enveloppes: Vec<crate::Enveloppe>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuAppareils {
    pub auteur: CleAuteur,
    /// Network addresses (opaque to the core: the transport encodes them).
    pub adresses: Vec<String>,
    pub horodatage: u64,
}

/// The addresses of my devices, signed by me.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppareilsSignes {
    pub contenu: ContenuAppareils,
    pub signature: Signature,
}

impl AppareilsSignes {
    pub fn verifier(&self) -> Resultat<()> {
        if self.contenu.adresses.is_empty() || self.contenu.adresses.len() > APPAREILS_MAX {
            return Err(Erreur::Refus("liste d'appareils invalide".into()));
        }
        self.contenu
            .auteur
            .verifier_avec_contexte(crate::identite::contexte::APPAREILS, &self.contenu, &self.signature)
    }
}

impl Compte {
    // --- Snapshot: phone → node ---

    pub fn instantane(&self) -> Resultat<Instantane> {
        self.instantane_sans(&[])
    }

    /// Snapshot leaving out the posts the node already has (`deja`), to keep exchanges small.
    pub fn instantane_sans(&self, deja: &[String]) -> Resultat<Instantane> {
        let mes_posts = self.mes_posts()?;
        let mut statuts = Vec::new();
        for post in &mes_posts {
            if let Some(statut) = self.statut(&post.id())? {
                statuts.push((post.id(), statut));
            }
        }
        Ok(Instantane {
            contacts: self.contacts()?,
            parrainages_recus: self.parrainages_recus()?,
            masques: self.liste(Liste::Masques)?,
            restreints: self.liste(Liste::Restreints)?,
            reglages: self.depot.reglages("")?,
            ids_mes_posts: mes_posts.iter().map(|p| p.id()).collect(),
            mes_posts: mes_posts.into_iter().filter(|p| !deja.contains(&p.id())).collect(),
            statuts,
        })
    }

    /// Makes this device (the personal node) a faithful copy of my phone's snapshot.
    /// Returns the number of my posts added.
    pub fn appliquer_instantane(&mut self, telephone: Instantane) -> Resultat<usize> {
        let voulus: Vec<CleAuteur> = telephone.contacts.iter().map(|c| c.cle).collect();
        for contact in self.contacts()? {
            if !voulus.contains(&contact.cle) {
                self.depot.retirer_contact(&contact.cle)?;
            }
        }
        for contact in &telephone.contacts {
            self.depot.enregistrer_contact(contact)?;
        }
        for parrainage in &telephone.parrainages_recus {
            self.depot.ajouter_parrainage_recu(parrainage)?;
        }
        for (liste, voulus) in [
            (Liste::Masques, &telephone.masques),
            (Liste::Restreints, &telephone.restreints),
        ] {
            for cle in self.liste(liste)? {
                if !voulus.contains(&cle) {
                    self.depot.modifier_liste(liste, &cle, false)?;
                }
            }
            for cle in voulus {
                self.depot.modifier_liste(liste, cle, true)?;
            }
        }
        self.appliquer_reglages(telephone.reglages)?;

        let moi = self.cle();
        for post in self.mes_posts()? {
            if !telephone.ids_mes_posts.contains(&post.id()) {
                self.depot.supprimer_post(&post.id())?;
                self.depot.definir_statut(&post.id(), None)?;
            }
        }
        let statuts: BTreeMap<String, Statut> = telephone.statuts.into_iter().collect();
        let mut ajoutes = 0;
        for post in telephone.mes_posts {
            if post.contenu.auteur != moi || post.verifier().is_err() {
                continue;
            }
            if self.depot.inserer_post(&post)? {
                ajoutes += 1;
            }
            self.depot.avancer_curseur(&moi, post.contenu.sequence)?;
        }
        // Statuses (suspended…) of all my posts, including those the node already had.
        for id in &telephone.ids_mes_posts {
            self.depot.definir_statut(id, statuts.get(id).copied())?;
        }
        Ok(ajoutes)
    }

    fn appliquer_reglages(&mut self, reglages: Vec<(String, Vec<u8>)>) -> Resultat<()> {
        let fusion = |cle: &str| PREFIXES_FUSION.iter().any(|p| cle.starts_with(p));
        for (cle, _) in self.depot.reglages("")? {
            if !fusion(&cle) && !reglages.iter().any(|(k, _)| *k == cle) {
                self.depot.definir_reglage(&cle, None)?;
            }
        }
        for (cle, valeur) in reglages {
            if cle.starts_with("dm:") {
                let recus: Vec<MessageDirect> = postcard::from_bytes(&valeur).unwrap_or_default();
                let mut tous: Vec<MessageDirect> = self
                    .depot
                    .reglage(&cle)?
                    .and_then(|b| postcard::from_bytes(&b).ok())
                    .unwrap_or_default();
                for m in recus {
                    if m.verifier().is_ok() && !tous.iter().any(|x| x.id() == m.id()) {
                        tous.push(m);
                    }
                }
                tous.sort_by_key(|m| m.contenu.horodatage);
                self.depot.definir_reglage(&cle, Some(&postcard::to_stdvec(&tous)?))?;
            } else if cle.starts_with("bulletins:") {
                let recus: Vec<crate::Bulletin> = postcard::from_bytes(&valeur).unwrap_or_default();
                let mut tous: Vec<crate::Bulletin> = self
                    .depot
                    .reglage(&cle)?
                    .and_then(|b| postcard::from_bytes(&b).ok())
                    .unwrap_or_default();
                for b in recus {
                    if b.verifier().is_ok() && !tous.iter().any(|x| x.contenu.votant == b.contenu.votant) {
                        tous.push(b);
                    }
                }
                self.depot.definir_reglage(&cle, Some(&postcard::to_stdvec(&tous)?))?;
            } else {
                self.depot.definir_reglage(&cle, Some(&valeur))?;
            }
        }
        Ok(())
    }

    /// Same as `appliquer_instantane`, between two accounts in the same process (simulation, tests).
    pub fn repliquer_depuis(&mut self, telephone: &Compte) -> Resultat<usize> {
        if telephone.cle() != self.cle() {
            return Err(Erreur::Refus("cet appareil appartient à quelqu'un d'autre".into()));
        }
        self.appliquer_instantane(telephone.instantane()?)
    }

    // --- Collection: node → phone ---

    /// What I (the node) hold from each contact and the phone does not have yet.
    /// `connus`: identifiers of the posts the phone already has.
    pub fn collecte(&self, connus: &[String]) -> Resultat<Collecte> {
        let mut reponses = Vec::new();
        let tous_bulletins: Vec<crate::Bulletin> = self
            .depot
            .reglages("bulletins:")?
            .into_iter()
            .flat_map(|(_, b)| postcard::from_bytes::<Vec<crate::Bulletin>>(&b).unwrap_or_default())
            .collect();
        // Jury decisions the node received travel to the phone with the first response.
        let (mut decisions, mut contestations) = self.decisions_a_transmettre(&[])?;
        for contact in self.contacts()? {
            let Some(manifeste) = self.depot.manifeste(&contact.cle)? else {
                continue;
            };
            let mut posts = Vec::new();
            for id in manifeste.ids() {
                if posts.len() >= crate::synchro::POSTS_PAR_REPONSE {
                    break;
                }
                if !connus.contains(&id) {
                    if let Some(post) = self.depot.post(&id)? {
                        posts.push(post);
                    }
                }
            }
            let messages = self
                .conversation(&contact.cle)?
                .into_iter()
                .filter(|m| m.contenu.de == contact.cle)
                .collect();
            let bulletins = tous_bulletins
                .iter()
                .filter(|b| b.contenu.votant == contact.cle)
                .cloned()
                .collect();
            reponses.push((
                contact.cle,
                Reponse::Contenu {
                    manifeste,
                    posts,
                    parrainages: contact.parrainages.clone(),
                    messages,
                    position: self.position_de(&contact.cle)?,
                    bulletins,
                    appareils: self.appareils_de(&contact.cle)?,
                    resultats: self.resultats_recus_de(&contact.cle)?,
                    rencontres: contact.rencontre.clone().into_iter().collect(),
                    enveloppes: vec![],
                    attestations: self.attestations_de(&contact.cle)?.map(|(a, _)| a),
                    attestations_tiers: vec![],
                    decisions: std::mem::take(&mut decisions),
                    contestations: std::mem::take(&mut contestations),
                    courrier: vec![],
                    refus: vec![],
                },
            ));
        }
        Ok(Collecte {
            reponses,
            enveloppes: self.enveloppes_recues()?,
        })
    }

    /// Integrates what my node collected. Each response is verified as in a normal sync.
    pub fn integrer_collecte(&mut self, collecte: Collecte) -> Resultat<crate::Bilan> {
        let mut total = crate::Bilan::default();
        for (auteur, reponse) in collecte.reponses {
            if let Ok(b) = self.integrer(auteur, reponse) {
                total.nouveaux += b.nouveaux;
                total.retires += b.retires;
                total.rejetes += b.rejetes;
                total.messages += b.messages;
                total.bulletins += b.bulletins;
                total.enveloppes += b.enveloppes;
                total.rejetes_palier += b.rejetes_palier;
                total.decisions += b.decisions;
            }
        }
        total.enveloppes += self.recevoir_enveloppes(collecte.enveloppes, None)?.len();
        Ok(total)
    }

    // --- Signed device list ---

    /// Declares where my contacts can reach me (my phone first, then my node).
    /// Signs a new list only if it changed. Returns `true` if it changed.
    pub fn definir_mes_appareils(&mut self, adresses: &[String]) -> Resultat<bool> {
        let mut adresses: Vec<String> = adresses.iter().filter(|a| !a.is_empty()).cloned().collect();
        adresses.dedup();
        adresses.truncate(APPAREILS_MAX);
        if adresses.is_empty() {
            return Err(Erreur::Refus("aucune adresse".into()));
        }
        if self.mes_appareils()?.is_some_and(|a| a.contenu.adresses == adresses) {
            return Ok(false);
        }
        let contenu = ContenuAppareils {
            auteur: self.cle(),
            adresses,
            horodatage: maintenant_ms(),
        };
        let signature = self.identite.signer_avec_contexte(crate::identite::contexte::APPAREILS, &contenu)?;
        let signes = AppareilsSignes { contenu, signature };
        self.depot
            .definir_reglage(REGLAGE_MES_APPAREILS, Some(&postcard::to_stdvec(&signes)?))?;
        Ok(true)
    }

    /// Network address of my personal node, if I paired one (phone side).
    pub fn noeud_perso(&self) -> Resultat<Option<String>> {
        Ok(self
            .depot
            .reglage(REGLAGE_NOEUD_PERSO)?
            .and_then(|b| String::from_utf8(b).ok()))
    }

    pub fn definir_noeud_perso(&mut self, adresse: Option<&str>) -> Resultat<()> {
        self.depot
            .definir_reglage(REGLAGE_NOEUD_PERSO, adresse.map(str::as_bytes))
    }

    pub fn mes_appareils(&self) -> Resultat<Option<AppareilsSignes>> {
        Ok(self
            .depot
            .reglage(REGLAGE_MES_APPAREILS)?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    pub fn appareils_de(&self, cle: &CleAuteur) -> Resultat<Option<AppareilsSignes>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_APPAREILS}{}", cle.hex()))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// Keeps a contact's device list if it is authentic and newer than the one I have.
    pub(crate) fn recevoir_appareils(&mut self, de: &CleAuteur, appareils: Option<AppareilsSignes>) -> Resultat<()> {
        let Some(appareils) = appareils else {
            return Ok(());
        };
        if appareils.contenu.auteur != *de || appareils.verifier().is_err() {
            return Ok(());
        }
        if self
            .appareils_de(de)?
            .is_some_and(|a| a.contenu.horodatage >= appareils.contenu.horodatage)
        {
            return Ok(());
        }
        self.depot.definir_reglage(
            &format!("{PREFIXE_APPAREILS}{}", de.hex()),
            Some(&postcard::to_stdvec(&appareils)?),
        )
    }

    /// Every address where this contact can be reached: their signed device list,
    /// otherwise the address from their invitation.
    pub fn adresses_de(&self, cle: &CleAuteur) -> Resultat<Vec<String>> {
        if let Some(a) = self.appareils_de(cle)? {
            return Ok(a.contenu.adresses);
        }
        Ok(self.contact(cle)?.and_then(|c| c.adresse_reseau).into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use crate::{Audience, StockageMemoire};

    use super::*;

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.51, 6.63).unwrap()
    }

    fn rencontre(a: &mut Compte, b: &mut Compte) {
        let ia = a.invitation(Some(format!("tel-{}", a.identite().nom))).unwrap();
        let ib = b.invitation(Some(format!("tel-{}", b.identite().nom))).unwrap();
        a.ajouter_contact(&ib).unwrap();
        b.ajouter_contact(&ia).unwrap();
    }

    fn synchro(lecteur: &mut Compte, source: &Compte) -> crate::Bilan {
        let demande = lecteur.demande(source.cle(), b"s", b"d").unwrap();
        let reponse = source.repondre(&demande, b"s", b"d");
        lecteur.integrer(source.cle(), reponse).unwrap()
    }

    fn noeud_de(telephone: &Compte) -> Compte {
        let mut noeud =
            Compte::avec_identite(Box::new(StockageMemoire::nouveau()), telephone.identite().clone()).unwrap();
        noeud.appliquer_instantane(telephone.instantane().unwrap()).unwrap();
        noeud
    }

    #[test]
    fn le_noeud_collecte_pendant_que_le_telephone_dort() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        let mut noeud = noeud_de(&alice);
        // Alice's phone sleeps; Bob publishes and writes to her; her node fetches it.
        bob.publier("Marché samedi", None, true, Audience::tous()).unwrap();
        bob.envoyer_message(&alice.cle(), "Tu viens ?").unwrap();
        assert_eq!(synchro(&mut noeud, &bob).nouveaux, 1);
        // Bob's phone goes to sleep; Alice's phone wakes up and gets it all from her node.
        let connus: Vec<String> = alice.fil_complet(usize::MAX).unwrap().iter().map(|p| p.id()).collect();
        let bilan = alice.integrer_collecte(noeud.collecte(&connus).unwrap()).unwrap();
        assert_eq!((bilan.nouveaux, bilan.messages), (1, 1));
        // The phone's next snapshot does not erase the message the node received.
        noeud.appliquer_instantane(alice.instantane().unwrap()).unwrap();
        assert_eq!(noeud.conversation(&bob.cle()).unwrap().len(), 1);
    }

    #[test]
    fn les_contacts_apprennent_l_adresse_du_noeud() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        rencontre(&mut alice, &mut bob);
        assert_eq!(bob.adresses_de(&alice.cle()).unwrap(), vec!["tel-Alice".to_string()]);
        let adresses = ["tel-Alice".to_string(), "noeud-Alice".to_string()];
        assert!(alice.definir_mes_appareils(&adresses).unwrap());
        assert!(!alice.definir_mes_appareils(&adresses).unwrap());
        alice.publier("Bonjour", None, true, Audience::tous()).unwrap();
        // Bob syncs with Alice's phone and learns about her node; the node serves her posts.
        synchro(&mut bob, &alice);
        assert_eq!(bob.adresses_de(&alice.cle()).unwrap(), adresses.to_vec());
        let mut carole = compte("Carole");
        rencontre(&mut alice, &mut carole);
        assert_eq!(synchro(&mut carole, &noeud_de(&alice)).nouveaux, 1);
    }

    #[test]
    fn liste_d_appareils_falsifiee_ignoree() {
        let (mut alice, mut bob, mut eve) = (compte("Alice"), compte("Bob"), compte("Eve"));
        rencontre(&mut alice, &mut bob);
        eve.definir_mes_appareils(&["chez-eve".to_string()]).unwrap();
        let mut fausse = eve.mes_appareils().unwrap().unwrap();
        fausse.contenu.auteur = alice.cle();
        bob.recevoir_appareils(&alice.cle(), Some(fausse)).unwrap();
        assert_eq!(bob.adresses_de(&alice.cle()).unwrap(), vec!["tel-Alice".to_string()]);
    }
}
