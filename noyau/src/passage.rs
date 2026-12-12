//! Passage contacts: the weak link created when a scanner acts on a Tilo point (contact the
//! seller, "I saw the cat", reply to a shop). `docs/design/points-tilo.md` §7.
//!
//! It keeps the "met in person" trust model intact:
//! - **limited messages**: `PASSAGE_MESSAGES_SEMAINE` each way per rolling week, text only,
//!   `PASSAGE_MESSAGE_MAX_CARACTERES` characters, no invitation or address inside;
//! - **no relay, no feed**: a passage contact is not a `Contact`: it is in no group or level,
//!   receives no manifest, sees none of my posts;
//! - **always labelled** (`Lien::Passage`): interfaces show "You do not know this person" and
//!   never show sponsorships;
//! - **expires after 30 days** (`PASSAGE_DUREE_MS`), unless the two people meet: a signed
//!   `Rencontre` turns it into a real contact and the passage record disappears;
//! - either side can end it at once (and hide the key).
//!
//! Every reply is a `Retour` sealed in an `Enveloppe` (`retour.rs`), kept in my outbox until
//! it expires and handed to whatever carrier works: contacts during sync (`synchro.rs`, two
//! hops), or the point's community mailbox (`boite.rs`).
//!
//! Storage: in the account settings (`passage:`, `passage_fil:`, `votes_point:`, …), like
//! points, so both stores, backups and the personal node keep them without a new table.

use serde::{Deserialize, Serialize};

use crate::depot::Liste;
use crate::limites::*;
use crate::points::{GenrePoint, IdPoint, TypePoint};
use crate::retour::{Enveloppe, GenreRetour, Retour};
use crate::{maintenant_ms, CleAuteur, Compte, Erreur, Lien, Resultat};

const PREFIXE_PASSAGE: &str = "passage:";
const PREFIXE_FIL: &str = "passage_fil:";
const PREFIXE_VOTES: &str = "votes_point:";
const PREFIXE_MON_VOTE: &str = "mon_vote_point:";
const PREFIXE_VUS: &str = "vus_point:";
pub(crate) const REGLAGE_SORTANTES: &str = "enveloppes_sortantes";
pub(crate) const REGLAGE_VUES: &str = "enveloppes_vues";
const JOUR_MS: u64 = 24 * 3600 * 1000;

/// A stranger I exchange with about one point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactPassage {
    pub cle: CleAuteur,
    /// Their name as signed (unverified: nobody I know vouches for them).
    pub nom: String,
    /// What we are talking about.
    pub point: IdPoint,
    pub titre_point: String,
    /// `true` when the point is mine (they scanned it); `false` when I scanned theirs.
    pub mon_point: bool,
    pub cree_le: u64,
    pub expire_le: u64,
    /// The contact of mine who carried their first envelope ("known via Marie"), if any.
    pub connu_via: Option<String>,
}

/// One line of a passage conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessagePassage {
    pub de_moi: bool,
    pub horodatage: u64,
    pub genre: GenreRetour,
}

/// Votes on one of my place questions, as my device counted them (consultative).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VotesPoint {
    pub options: Vec<String>,
    /// Votes per option.
    pub voix: Vec<usize>,
    pub votants: usize,
    /// Voters who are contacts of mine (the rest are keys nobody I know vouches for: a key
    /// farm shows here as a crowd of strangers).
    pub votants_connus: usize,
    pub cloturee: bool,
}

/// What an envelope received brought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recu {
    /// A message in a passage conversation (first contact, "seen", or a later message).
    Passage(CleAuteur),
    /// A vote on one of my place questions.
    Vote(IdPoint),
}

fn refus(texte: impl Into<String>) -> Erreur {
    Erreur::Refus(texte.into())
}

fn cle_passage(cle: &CleAuteur) -> String {
    format!("{PREFIXE_PASSAGE}{}", cle.hex())
}

fn cle_fil(cle: &CleAuteur) -> String {
    format!("{PREFIXE_FIL}{}", cle.hex())
}

impl Compte {
    fn lire<T: serde::de::DeserializeOwned + Default>(&self, cle: &str) -> Resultat<T> {
        Ok(self
            .depot
            .reglage(cle)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    fn ecrire<T: Serialize>(&mut self, cle: &str, valeur: &T) -> Resultat<()> {
        self.depot.definir_reglage(cle, Some(&postcard::to_stdvec(valeur)?))
    }

    // --- Passage contacts ---

    /// My live passage contacts, most recent first.
    pub fn passages(&self) -> Resultat<Vec<ContactPassage>> {
        let maintenant = maintenant_ms();
        let mut liste: Vec<ContactPassage> = self
            .depot
            .reglages(PREFIXE_PASSAGE)?
            .into_iter()
            .filter_map(|(_, b)| postcard::from_bytes::<ContactPassage>(&b).ok())
            .filter(|p| p.expire_le > maintenant)
            .collect();
        liste.sort_by_key(|p| std::cmp::Reverse(self.dernier_passage(&p.cle).unwrap_or(p.cree_le)));
        Ok(liste)
    }

    pub fn passage(&self, cle: &CleAuteur) -> Resultat<Option<ContactPassage>> {
        Ok(self
            .depot
            .reglage(&cle_passage(cle))?
            .and_then(|b| postcard::from_bytes::<ContactPassage>(&b).ok())
            .filter(|p| p.expire_le > maintenant_ms()))
    }

    fn dernier_passage(&self, cle: &CleAuteur) -> Option<u64> {
        self.fil_brut(cle).ok()?.last().map(|r| r.contenu.horodatage)
    }

    /// How I know this person if they are only a passage contact.
    pub fn lien_passage(&self, cle: &CleAuteur) -> Resultat<Option<Lien>> {
        Ok(self.passage(cle)?.map(|p| Lien::Passage { point: p.point }))
    }

    fn fil_brut(&self, cle: &CleAuteur) -> Resultat<Vec<Retour>> {
        self.lire(&cle_fil(cle))
    }

    /// The conversation with a passage contact, oldest first.
    pub fn conversation_passage(&self, cle: &CleAuteur) -> Resultat<Vec<MessagePassage>> {
        let moi = self.cle();
        Ok(self
            .fil_brut(cle)?
            .into_iter()
            .map(|r| MessagePassage {
                de_moi: r.contenu.de == moi,
                horodatage: r.contenu.horodatage,
                genre: r.contenu.genre,
            })
            .collect())
    }

    fn ajouter_au_fil(&mut self, cle: &CleAuteur, retour: Retour) -> Resultat<bool> {
        let mut fil = self.fil_brut(cle)?;
        if fil.iter().any(|r| r.signature == retour.signature) {
            return Ok(false);
        }
        fil.push(retour);
        fil.sort_by_key(|r| r.contenu.horodatage);
        self.ecrire(&cle_fil(cle), &fil)?;
        Ok(true)
    }

    /// Messages sent (`de_moi`) or received in the last 7 days with this person.
    fn messages_semaine(&self, cle: &CleAuteur, de_moi: bool) -> Resultat<usize> {
        let depuis = maintenant_ms().saturating_sub(FENETRE_QUOTA_MS);
        let moi = self.cle();
        Ok(self
            .fil_brut(cle)?
            .iter()
            .filter(|r| (r.contenu.de == moi) == de_moi && r.contenu.horodatage > depuis)
            .count())
    }

    /// Messages I may still send this week to this passage contact.
    pub fn messages_passage_restants(&self, cle: &CleAuteur) -> Resultat<usize> {
        Ok(PASSAGE_MESSAGES_SEMAINE.saturating_sub(self.messages_semaine(cle, true)?))
    }

    fn creer_passage(&mut self, cle: CleAuteur, nom: &str, point: IdPoint, mon_point: bool, via: Option<String>) -> Resultat<()> {
        if self.passage(&cle)?.is_some() {
            return Ok(());
        }
        if self.passages()?.len() >= PASSAGES_MAX {
            return Err(refus("trop de contacts de passage en cours"));
        }
        let titre_point = self
            .point(&point)?
            .map(|c| c.point().contenu.titre.clone())
            .unwrap_or_default();
        let maintenant = maintenant_ms();
        let passage = ContactPassage {
            cle,
            nom: nom.trim().to_string(),
            point,
            titre_point,
            mon_point,
            cree_le: maintenant,
            expire_le: maintenant + PASSAGE_DUREE_MS,
            connu_via: via,
        };
        self.ecrire(&cle_passage(&cle), &passage)
    }

    /// Ends a passage contact at once and hides the key.
    pub fn terminer_passage(&mut self, cle: &CleAuteur) -> Resultat<()> {
        self.oublier_passage(cle)?;
        self.depot.modifier_liste(Liste::Masques, cle, true)
    }

    fn oublier_passage(&mut self, cle: &CleAuteur) -> Resultat<()> {
        self.depot.definir_reglage(&cle_passage(cle), None)?;
        self.depot.definir_reglage(&cle_fil(cle), None)
    }

    /// A signed meeting turned this person into a real contact: the passage record goes.
    pub(crate) fn passage_rencontre(&mut self, cle: &CleAuteur) -> Resultat<()> {
        if self.depot.reglage(&cle_passage(cle))?.is_some() {
            self.oublier_passage(cle)?;
        }
        Ok(())
    }

    // --- Sending ---

    /// The live point of someone else I act on.
    fn point_d_autrui(&self, id: &IdPoint) -> Resultat<crate::PointConnu> {
        let connu = self.point(id)?.ok_or_else(|| refus("point inconnu : scannez-le d'abord"))?;
        if connu.point().contenu.auteur == self.cle() {
            return Err(refus("c'est votre point"));
        }
        if !connu.vivant(maintenant_ms()) {
            return Err(refus("ce point est terminé"));
        }
        Ok(connu)
    }

    /// Contacts a point's author (listing, shop window, place, article): opens a passage
    /// contact. A real contact is written to directly instead.
    pub fn contacter_point(&mut self, id: &IdPoint, texte: &str) -> Resultat<Enveloppe> {
        let connu = self.point_d_autrui(id)?;
        if matches!(connu.point().type_point(), TypePoint::Question) {
            return Err(refus("on répond à une question en votant"));
        }
        self.premier_retour(&connu, GenreRetour::Contact { texte: texte.trim().into() })
    }

    /// "I saw it" on a lost/found point, with the 5 km zone where (optional).
    pub fn signaler_vu(&mut self, id: &IdPoint, texte: &str, zone: Option<String>) -> Resultat<Enveloppe> {
        let connu = self.point_d_autrui(id)?;
        if !matches!(connu.point().type_point(), TypePoint::Recherche) {
            return Err(refus("seulement pour un avis de recherche"));
        }
        self.premier_retour(
            &connu,
            GenreRetour::Vu {
                texte: texte.trim().into(),
                zone,
            },
        )
    }

    fn premier_retour(&mut self, connu: &crate::PointConnu, genre: GenreRetour) -> Resultat<Enveloppe> {
        self.verifier_pas_bloque()?;
        let auteur = connu.point().contenu.auteur;
        if self.est_contact(&auteur)? {
            return Err(refus("déjà dans vos contacts : écrivez-lui directement"));
        }
        if self.messages_passage_restants(&auteur)? == 0 {
            return Err(refus(format!("{PASSAGE_MESSAGES_SEMAINE} messages par semaine au plus")));
        }
        let id = connu.id();
        let nom = connu.point().contenu.nom_auteur.clone();
        let retour = Retour::signer(&self.identite, id, auteur, genre, maintenant_ms())?;
        let enveloppe = self.poster(&retour, &connu.point().contenu.boites)?;
        self.creer_passage(auteur, &nom, id, false, None)?;
        self.ajouter_au_fil(&auteur, retour)?;
        Ok(enveloppe)
    }

    /// Votes on a place question (consultative, signed and open to the author). Once.
    pub fn voter_point(&mut self, id: &IdPoint, choix: u8) -> Resultat<Enveloppe> {
        self.verifier_pas_bloque()?;
        let connu = self.point_d_autrui(id)?;
        let GenrePoint::Question { options, cloture } = &connu.point().contenu.genre else {
            return Err(refus("ce point n'est pas une question"));
        };
        if maintenant_ms() > *cloture {
            return Err(refus("la question est close"));
        }
        if choix as usize >= options.len() {
            return Err(refus("choix invalide"));
        }
        if self.mon_vote_point(id)?.is_some() {
            return Err(refus("vous avez déjà voté"));
        }
        let auteur = connu.point().contenu.auteur;
        let retour = Retour::signer(&self.identite, *id, auteur, GenreRetour::Vote { choix }, maintenant_ms())?;
        let enveloppe = self.poster(&retour, &connu.point().contenu.boites)?;
        self.ecrire(&format!("{PREFIXE_MON_VOTE}{}", id.hex()), &Some(choix))?;
        Ok(enveloppe)
    }

    /// My vote on someone else's place question, if I voted.
    pub fn mon_vote_point(&self, id: &IdPoint) -> Resultat<Option<u8>> {
        self.lire(&format!("{PREFIXE_MON_VOTE}{}", id.hex()))
    }

    /// Writes to a passage contact (both sides), within the weekly limit.
    pub fn ecrire_passage(&mut self, cle: &CleAuteur, texte: &str) -> Resultat<Enveloppe> {
        self.verifier_pas_bloque()?;
        let passage = self.passage(cle)?.ok_or_else(|| refus("pas de contact de passage avec cette personne"))?;
        if self.messages_passage_restants(cle)? == 0 {
            return Err(refus(format!("{PASSAGE_MESSAGES_SEMAINE} messages par semaine au plus")));
        }
        let retour = Retour::signer(
            &self.identite,
            passage.point,
            *cle,
            GenreRetour::Message { texte: texte.trim().into() },
            maintenant_ms(),
        )?;
        let boites = self
            .point(&passage.point)?
            .map(|c| c.point().contenu.boites.clone())
            .unwrap_or_default();
        // My own point's mailbox does not carry my answers to the scanner (it only serves
        // envelopes for the point's author); they go by sync carriers.
        let boites = if passage.mon_point { vec![] } else { boites };
        let enveloppe = self.poster(&retour, &boites)?;
        self.ajouter_au_fil(cle, retour)?;
        Ok(enveloppe)
    }

    /// Seals and files in the outbox; with a proof of work when a mailbox may carry it.
    fn poster(&mut self, retour: &Retour, boites: &[String]) -> Resultat<Enveloppe> {
        let maintenant = maintenant_ms();
        let mut enveloppe = Enveloppe::sceller(retour, maintenant)?;
        if !boites.is_empty() {
            enveloppe.prouver_travail(ENVELOPPE_TRAVAIL_BITS);
        }
        let mut sortantes = self.enveloppes_sortantes()?;
        if sortantes.len() >= ENVELOPPES_SORTANTES_MAX {
            return Err(refus("trop d'envois en attente : synchronisez d'abord"));
        }
        sortantes.push(enveloppe.clone());
        self.ecrire(REGLAGE_SORTANTES, &sortantes)?;
        Ok(enveloppe)
    }

    /// My envelopes waiting for a carrier (kept until they expire: carriers and recipients
    /// drop duplicates).
    pub fn enveloppes_sortantes(&self) -> Resultat<Vec<Enveloppe>> {
        let maintenant = maintenant_ms();
        Ok(self
            .lire::<Vec<Enveloppe>>(REGLAGE_SORTANTES)?
            .into_iter()
            .filter(|e| e.expire_le > maintenant)
            .collect())
    }

    // --- Receiving ---

    /// Opens the envelopes addressed to me (from a mailbox or a carrier) and files what they
    /// bring. `via`: the contact who carried them, if any. Returns what was new.
    pub fn recevoir_enveloppes(&mut self, enveloppes: Vec<Enveloppe>, via: Option<CleAuteur>) -> Resultat<Vec<Recu>> {
        let mut recus = Vec::new();
        for e in enveloppes {
            if let Ok(Some(r)) = self.recevoir_enveloppe(&e, via) {
                recus.push(r);
            }
        }
        Ok(recus)
    }

    fn recevoir_enveloppe(&mut self, e: &Enveloppe, via: Option<CleAuteur>) -> Resultat<Option<Recu>> {
        let maintenant = maintenant_ms();
        if e.pour != self.cle() || e.verifier_forme(maintenant).is_err() {
            return Ok(None);
        }
        let empreinte = e.empreinte();
        let mut vues: Vec<([u8; 32], u64)> = self.lire(REGLAGE_VUES)?;
        if vues.iter().any(|(v, _)| *v == empreinte) {
            return Ok(None);
        }
        let retour = e.ouvrir(&self.identite)?;
        vues.retain(|(_, expire)| *expire > maintenant);
        vues.push((empreinte, e.expire_le));
        let surplus = vues.len().saturating_sub(ENVELOPPES_VUES_MAX);
        vues.drain(..surplus);
        self.ecrire(REGLAGE_VUES, &vues)?;
        let de = retour.contenu.de;
        if self.depot.liste(Liste::Masques)?.contains(&de) {
            return Ok(None);
        }
        // Dated in the future beyond clock drift: refused.
        if retour.contenu.horodatage > maintenant + ECART_HORLOGE_RENCONTRE_MS {
            return Ok(None);
        }
        let point = retour.contenu.point;
        match &retour.contenu.genre {
            GenreRetour::Vote { choix } => {
                let Some(connu) = self.point(&point)? else { return Ok(None) };
                let c = &connu.point().contenu;
                let GenrePoint::Question { options, cloture } = &c.genre else { return Ok(None) };
                if c.auteur != self.cle() || *choix as usize >= options.len() || retour.contenu.horodatage > *cloture {
                    return Ok(None);
                }
                let cle = format!("{PREFIXE_VOTES}{}", point.hex());
                let mut votes: Vec<Retour> = self.lire(&cle)?;
                if votes.iter().any(|v| v.contenu.de == de) {
                    return Ok(None); // one vote per key, the first one counts
                }
                votes.push(retour);
                self.ecrire(&cle, &votes)?;
                Ok(Some(Recu::Vote(point)))
            }
            GenreRetour::Contact { .. } | GenreRetour::Vu { .. } => {
                let Some(connu) = self.point(&point)? else { return Ok(None) };
                if connu.point().contenu.auteur != self.cle() {
                    return Ok(None);
                }
                let vu = matches!(retour.contenu.genre, GenreRetour::Vu { .. });
                if vu != matches!(connu.point().type_point(), TypePoint::Recherche) {
                    return Ok(None);
                }
                if vu {
                    let cle = format!("{PREFIXE_VUS}{}", point.hex());
                    let depuis = maintenant.saturating_sub(JOUR_MS);
                    let mut jours: Vec<u64> = self.lire(&cle)?;
                    jours.retain(|t| *t > depuis);
                    if jours.len() >= VUS_PAR_JOUR_MAX {
                        return Ok(None);
                    }
                    jours.push(maintenant);
                    self.ecrire(&cle, &jours)?;
                }
                if self.messages_semaine(&de, false)? >= PASSAGE_MESSAGES_SEMAINE {
                    return Ok(None);
                }
                let via = match via {
                    Some(v) => self.depot.contact(&v)?.map(|c| c.nom),
                    None => None,
                };
                let nom = retour.contenu.nom.clone();
                self.creer_passage(de, &nom, point, true, via)?;
                Ok(self.ajouter_au_fil(&de, retour)?.then_some(Recu::Passage(de)))
            }
            GenreRetour::Message { .. } => {
                let Some(passage) = self.passage(&de)? else { return Ok(None) };
                if passage.point != point || self.messages_semaine(&de, false)? >= PASSAGE_MESSAGES_SEMAINE {
                    return Ok(None);
                }
                Ok(self.ajouter_au_fil(&de, retour)?.then_some(Recu::Passage(de)))
            }
        }
    }

    /// The votes on one of my place questions (author only).
    pub fn votes_point(&self, id: &IdPoint) -> Resultat<Option<VotesPoint>> {
        let Some(connu) = self.point(id)? else { return Ok(None) };
        let c = &connu.point().contenu;
        let GenrePoint::Question { options, cloture } = &c.genre else { return Ok(None) };
        if c.auteur != self.cle() {
            return Ok(None);
        }
        let votes: Vec<Retour> = self.lire(&format!("{PREFIXE_VOTES}{}", id.hex()))?;
        let mut voix = vec![0; options.len()];
        let mut connus = 0;
        for v in &votes {
            if let GenreRetour::Vote { choix } = v.contenu.genre {
                if let Some(n) = voix.get_mut(choix as usize) {
                    *n += 1;
                }
            }
            if self.est_contact(&v.contenu.de)? {
                connus += 1;
            }
        }
        Ok(Some(VotesPoint {
            options: options.clone(),
            voix,
            votants: votes.len(),
            votants_connus: connus,
            cloturee: maintenant_ms() > *cloture,
        }))
    }

    // --- Expiry ---

    /// Forgets expired passage contacts, those met in person since, and expired envelopes.
    pub(crate) fn purger_passages(&mut self) -> Resultat<usize> {
        let maintenant = maintenant_ms();
        let mut retires = 0;
        for (cle, brut) in self.depot.reglages(PREFIXE_PASSAGE)? {
            let Ok(p) = postcard::from_bytes::<ContactPassage>(&brut) else {
                self.depot.definir_reglage(&cle, None)?;
                continue;
            };
            let rencontre = self.depot.contact(&p.cle)?.is_some_and(|c| c.rencontre_prouvee());
            if p.expire_le <= maintenant || rencontre {
                self.oublier_passage(&p.cle)?;
                retires += 1;
            }
        }
        let sortantes = self.enveloppes_sortantes()?;
        self.ecrire(REGLAGE_SORTANTES, &sortantes)?;
        let mut vues: Vec<([u8; 32], u64)> = self.lire(REGLAGE_VUES)?;
        vues.retain(|(_, expire)| *expire > maintenant);
        self.ecrire(REGLAGE_VUES, &vues)?;
        Ok(retires)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horloge::regler_heure_simulee;
    use crate::points::{BrouillonPoint, QuoiRecherche};
    use crate::{PointPartage, StockageMemoire};

    const DEBUT: u64 = 1_803_884_400_000;

    fn compte(nom: &str, points: i64) -> Compte {
        let mut c = Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap();
        c.regler_points_simulation(points).unwrap();
        c
    }

    fn vente(vendeuse: &mut Compte) -> PointPartage {
        vendeuse
            .creer_point(BrouillonPoint::nouveau(
                "Vélo d'enfant",
                "16 pouces, bon état.",
                GenrePoint::Annonce {
                    prix_centimes: Some(4000),
                    don: false,
                    pret: false,
                },
            ))
            .unwrap()
    }

    fn livrer(de: &mut Compte, a: &mut Compte) -> Vec<Recu> {
        let sortantes = de.enveloppes_sortantes().unwrap();
        a.recevoir_enveloppes(sortantes, None).unwrap()
    }

    #[test]
    fn contacter_le_vendeur_cree_un_contact_de_passage_des_deux_cotes() {
        regler_heure_simulee(Some(DEBUT));
        let mut vendeuse = compte("Vendeuse", 30);
        let mut acheteur = compte("Acheteur", 0);
        let partage = vente(&mut vendeuse);
        let id = partage.point.id();
        acheteur.integrer_point(partage).unwrap();
        acheteur.contacter_point(&id, "Toujours dispo ?").unwrap();
        let cle_v = vendeuse.cle();
        let cle_a = acheteur.cle();
        assert_eq!(
            acheteur.lien_passage(&cle_v).unwrap(),
            Some(Lien::Passage { point: id })
        );
        assert!(!acheteur.est_contact(&cle_v).unwrap(), "not a real contact");

        assert_eq!(livrer(&mut acheteur, &mut vendeuse), vec![Recu::Passage(cle_a)]);
        assert!(livrer(&mut acheteur, &mut vendeuse).is_empty(), "duplicates dropped");
        let p = vendeuse.passage(&cle_a).unwrap().unwrap();
        assert!(p.mon_point);
        assert_eq!(p.titre_point, "Vélo d'enfant");
        vendeuse.ecrire_passage(&cle_a, "Oui, passez samedi").unwrap();
        livrer(&mut vendeuse, &mut acheteur);
        let fil = acheteur.conversation_passage(&cle_v).unwrap();
        assert_eq!(fil.len(), 2);
        assert!(fil[0].de_moi && !fil[1].de_moi);
        // A passage contact sees none of my posts: it is not a contact at all.
        vendeuse
            .publier("Mon post", None, true, crate::Audience::tous())
            .unwrap();
        assert!(vendeuse.manifeste_pour(&cle_a, false).unwrap().ids().is_empty());
        regler_heure_simulee(None);
    }

    #[test]
    fn messages_limites_par_semaine_dans_les_deux_sens() {
        regler_heure_simulee(Some(DEBUT));
        let mut vendeuse = compte("Vendeuse", 30);
        let mut acheteur = compte("Acheteur", 0);
        let partage = vente(&mut vendeuse);
        let id = partage.point.id();
        acheteur.integrer_point(partage).unwrap();
        acheteur.contacter_point(&id, "Bonjour").unwrap();
        let cle_v = vendeuse.cle();
        for i in 1..PASSAGE_MESSAGES_SEMAINE {
            acheteur.ecrire_passage(&cle_v, &format!("message {i}")).unwrap();
        }
        assert!(acheteur.ecrire_passage(&cle_v, "un de trop").is_err());
        assert_eq!(acheteur.messages_passage_restants(&cle_v).unwrap(), 0);
        livrer(&mut acheteur, &mut vendeuse);
        assert_eq!(
            vendeuse.conversation_passage(&acheteur.cle()).unwrap().len(),
            PASSAGE_MESSAGES_SEMAINE
        );
        // A forged extra message (signed by hand) is dropped by the receiver.
        let r = Retour::signer(
            acheteur.identite(),
            id,
            cle_v,
            GenreRetour::Message { texte: "encore".into() },
            maintenant_ms(),
        )
        .unwrap();
        let e = Enveloppe::sceller(&r, maintenant_ms()).unwrap();
        assert!(vendeuse.recevoir_enveloppes(vec![e], None).unwrap().is_empty());
        // A week later, writing is possible again.
        regler_heure_simulee(Some(DEBUT + FENETRE_QUOTA_MS + 1000));
        assert!(acheteur.ecrire_passage(&cle_v, "Je repasse ?").is_ok());
        regler_heure_simulee(None);
    }

    #[test]
    fn expire_apres_trente_jours_sauf_rencontre() {
        regler_heure_simulee(Some(DEBUT));
        let mut vendeuse = compte("Vendeuse", 30);
        let mut acheteur = compte("Acheteur", 0);
        let mut autre = compte("Autre", 0);
        let partage = vente(&mut vendeuse);
        let id = partage.point.id();
        acheteur.integrer_point(partage.clone()).unwrap();
        autre.integrer_point(partage).unwrap();
        acheteur.contacter_point(&id, "Bonjour").unwrap();
        autre.contacter_point(&id, "Bonjour aussi").unwrap();
        livrer(&mut acheteur, &mut vendeuse);
        livrer(&mut autre, &mut vendeuse);
        assert_eq!(vendeuse.passages().unwrap().len(), 2);
        // The seller and the buyer meet: the passage contact becomes a real contact.
        crate::rencontre::se_rencontrer(&mut vendeuse, &mut acheteur).unwrap();
        vendeuse.purger().unwrap();
        assert!(vendeuse.passage(&acheteur.cle()).unwrap().is_none());
        assert!(vendeuse.contact(&acheteur.cle()).unwrap().unwrap().rencontre_prouvee());
        assert!(acheteur.passage(&vendeuse.cle()).unwrap().is_none(), "met: upgraded on both sides");
        // The other one expires after 30 days.
        regler_heure_simulee(Some(DEBUT + PASSAGE_DUREE_MS + 1));
        assert!(vendeuse.passages().unwrap().is_empty());
        vendeuse.purger().unwrap();
        assert!(vendeuse.conversation_passage(&autre.cle()).unwrap().is_empty(), "erased");
        regler_heure_simulee(None);
    }

    #[test]
    fn terminer_masque_la_cle() {
        regler_heure_simulee(Some(DEBUT));
        let mut vendeuse = compte("Vendeuse", 30);
        let mut acheteur = compte("Acheteur", 0);
        let partage = vente(&mut vendeuse);
        let id = partage.point.id();
        acheteur.integrer_point(partage).unwrap();
        acheteur.contacter_point(&id, "Bonjour").unwrap();
        livrer(&mut acheteur, &mut vendeuse);
        vendeuse.terminer_passage(&acheteur.cle()).unwrap();
        assert!(vendeuse.passages().unwrap().is_empty());
        acheteur.ecrire_passage(&vendeuse.cle(), "Allô ?").unwrap();
        assert!(livrer(&mut acheteur, &mut vendeuse).is_empty(), "hidden key: dropped");
        regler_heure_simulee(None);
    }

    #[test]
    fn chat_vu_et_vote_sur_une_question() {
        regler_heure_simulee(Some(DEBUT));
        let mut proprio = compte("Proprio", 30);
        let mut voisin = compte("Voisin", 0);
        let chat = proprio
            .creer_point(BrouillonPoint::nouveau(
                "Chat perdu",
                "Tigré, collier rouge.",
                GenrePoint::Recherche {
                    quoi: QuoiRecherche::Animal,
                    perdu: true,
                },
            ))
            .unwrap();
        let id_chat = chat.point.id();
        voisin.integrer_point(chat).unwrap();
        assert!(voisin.contacter_point(&id_chat, "x").is_ok(), "contact allowed too");
        voisin
            .signaler_vu(&id_chat, "Vu près de la fontaine", Some(proprio.identite().zone.clone()))
            .unwrap();
        livrer(&mut voisin, &mut proprio);
        let fil = proprio.conversation_passage(&voisin.cle()).unwrap();
        assert!(matches!(fil.last().unwrap().genre, GenreRetour::Vu { .. }));

        // A place question: votes counted by the author, one per key.
        let mut commune = compte("Commune", 2_000);
        let question = commune
            .creer_point(BrouillonPoint::nouveau(
                "Banc sous le tilleul",
                "Le remplacer ?",
                GenrePoint::Question {
                    options: vec!["Oui".into(), "Non".into()],
                    cloture: DEBUT + 3 * JOUR_MS,
                },
            ))
            .unwrap();
        let id_q = question.point.id();
        voisin.integrer_point(question.clone()).unwrap();
        assert!(voisin.contacter_point(&id_q, "x").is_err(), "a question is answered by voting");
        assert!(voisin.voter_point(&id_q, 5).is_err());
        voisin.voter_point(&id_q, 0).unwrap();
        assert!(voisin.voter_point(&id_q, 1).is_err(), "once");
        assert_eq!(voisin.mon_vote_point(&id_q).unwrap(), Some(0));
        livrer(&mut voisin, &mut commune);
        // A forged second vote of the same key is not counted.
        let r = Retour::signer(voisin.identite(), id_q, commune.cle(), GenreRetour::Vote { choix: 1 }, maintenant_ms())
            .unwrap();
        commune
            .recevoir_enveloppes(vec![Enveloppe::sceller(&r, maintenant_ms()).unwrap()], None)
            .unwrap();
        // A key farm: ten fresh keys vote "no". They count, but show as strangers.
        for i in 0..10 {
            let mut fausse = compte(&format!("Clé {i}"), 0);
            fausse.integrer_point(question.clone()).unwrap();
            fausse.voter_point(&id_q, 1).unwrap();
            livrer(&mut fausse, &mut commune);
        }
        let v = commune.votes_point(&id_q).unwrap().unwrap();
        assert_eq!(v.voix, vec![1, 10]);
        assert_eq!(v.votants, 11);
        assert_eq!(v.votants_connus, 0);
        assert!(voisin.votes_point(&id_q).unwrap().is_none(), "author only");
        // After closing, votes are refused.
        regler_heure_simulee(Some(DEBUT + 4 * JOUR_MS));
        let mut tard = compte("Tard", 0);
        assert!(tard.integrer_point(question).is_ok());
        assert!(tard.voter_point(&id_q, 0).is_err());
        regler_heure_simulee(None);
    }
}
