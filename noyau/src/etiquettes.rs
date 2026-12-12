//! Keeping my contacts up to date: private hashtags, recent contacts, contacts still to file.
//!
//! - **Hashtags** (`#plombier`, `#chorale`…) help find an acquaintance or a professional contact
//!   again. They belong to me only: stored in my settings, never sent to anyone (not even to the
//!   tagged person), carried only by my backup and my personal node. Only contacts filed in
//!   *Pro* or *Acquaintances* can be tagged: family and neighbours are found by their group.
//! - **Recent contacts**: when each contact was added, so the app can list the new ones.
//! - **To file**: a contact never filed by hand (new contacts land in *Acquaintances*, level 3).

use crate::limites::{CONTACTS_RECENTS_MS, ETIQUETTES_PAR_CONTACT_MAX, ETIQUETTE_MAX_CARACTERES};
use crate::{maintenant_ms, CleAuteur, Compte, Contact, Erreur, Groupe, Resultat};

const PREFIXE_ETIQUETTES: &str = "etiquettes:";
const PREFIXE_AJOUT: &str = "contact_ajoute:";
const PREFIXE_CLASSE: &str = "contact_classe:";

/// Groups whose contacts can carry hashtags.
pub fn groupe_etiquetable(groupe: Option<Groupe>) -> bool {
    matches!(groupe, Some(Groupe::Pro) | Some(Groupe::Connaissances))
}

/// `"#Chorale "` → `"chorale"`. Letters, digits, `-` and `_` only; `None` if nothing is left.
pub fn normaliser_etiquette(texte: &str) -> Option<String> {
    let t: String = texte
        .trim()
        .trim_start_matches('#')
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .flat_map(char::to_lowercase)
        .take(ETIQUETTE_MAX_CARACTERES)
        .collect();
    (!t.is_empty()).then_some(t)
}

impl Compte {
    fn reglage_liste(&self, cle: &str) -> Resultat<Vec<String>> {
        Ok(self
            .depot
            .reglage(cle)?
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default())
    }

    /// My private hashtags on this contact (empty outside *Pro* and *Acquaintances*).
    pub fn etiquettes(&self, cle: &CleAuteur) -> Resultat<Vec<String>> {
        let Some(contact) = self.depot.contact(cle)? else {
            return Ok(vec![]);
        };
        if !groupe_etiquetable(contact.groupe) {
            return Ok(vec![]);
        }
        self.reglage_liste(&format!("{PREFIXE_ETIQUETTES}{}", cle.hex()))
    }

    /// Replaces my hashtags on this contact (normalised, without duplicates).
    pub fn definir_etiquettes(&mut self, cle: &CleAuteur, etiquettes: &[String]) -> Resultat<Vec<String>> {
        let contact = self.depot.contact(cle)?.ok_or(Erreur::AuteurInconnu)?;
        if !groupe_etiquetable(contact.groupe) {
            return Err(Erreur::Refus(
                "seuls les contacts Pro ou Connaissances reçoivent des hashtags".into(),
            ));
        }
        let mut liste: Vec<String> = Vec::new();
        for e in etiquettes.iter().filter_map(|e| normaliser_etiquette(e)) {
            if !liste.contains(&e) {
                liste.push(e);
            }
        }
        if liste.len() > ETIQUETTES_PAR_CONTACT_MAX {
            return Err(Erreur::Refus(format!(
                "au plus {ETIQUETTES_PAR_CONTACT_MAX} hashtags par contact"
            )));
        }
        let cle_reglage = format!("{PREFIXE_ETIQUETTES}{}", cle.hex());
        if liste.is_empty() {
            self.depot.definir_reglage(&cle_reglage, None)?;
        } else {
            self.depot.definir_reglage(&cle_reglage, Some(&postcard::to_stdvec(&liste)?))?;
        }
        Ok(liste)
    }

    /// All my hashtags in use, with how many contacts carry each, most used first.
    pub fn etiquettes_utilisees(&self) -> Resultat<Vec<(String, usize)>> {
        let mut compte: Vec<(String, usize)> = Vec::new();
        for c in self.contacts()? {
            for e in self.etiquettes(&c.cle)? {
                match compte.iter_mut().find(|(x, _)| *x == e) {
                    Some((_, n)) => *n += 1,
                    None => compte.push((e, 1)),
                }
            }
        }
        compte.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        Ok(compte)
    }

    /// Contacts carrying this hashtag.
    pub fn contacts_etiquetes(&self, etiquette: &str) -> Resultat<Vec<Contact>> {
        let Some(e) = normaliser_etiquette(etiquette) else {
            return Ok(vec![]);
        };
        let mut sortie = Vec::new();
        for c in self.contacts()? {
            if self.etiquettes(&c.cle)?.contains(&e) {
                sortie.push(c);
            }
        }
        Ok(sortie)
    }

    pub(crate) fn noter_ajout_contact(&mut self, cle: &CleAuteur) -> Resultat<()> {
        self.depot
            .definir_reglage(&format!("{PREFIXE_AJOUT}{}", cle.hex()), Some(&maintenant_ms().to_le_bytes()))
    }

    pub(crate) fn noter_contact_classe(&mut self, cle: &CleAuteur) -> Resultat<()> {
        self.depot.definir_reglage(&format!("{PREFIXE_CLASSE}{}", cle.hex()), Some(&[1]))
    }

    /// When I added this contact (unknown for contacts added before this was recorded).
    pub fn contact_ajoute_le(&self, cle: &CleAuteur) -> Resultat<Option<u64>> {
        Ok(self
            .depot
            .reglage(&format!("{PREFIXE_AJOUT}{}", cle.hex()))?
            .and_then(|b| b.as_slice().try_into().ok().map(u64::from_le_bytes)))
    }

    /// Never filed by hand: still in the default group, waiting for me to sort it.
    pub fn contact_a_classer(&self, cle: &CleAuteur) -> Resultat<bool> {
        Ok(self.contact_ajoute_le(cle)?.is_some()
            && self.depot.reglage(&format!("{PREFIXE_CLASSE}{}", cle.hex()))?.is_none())
    }

    /// Contacts added during the last `CONTACTS_RECENTS_MS` (30 days), newest first.
    pub fn contacts_recents(&self) -> Resultat<Vec<Contact>> {
        let limite = maintenant_ms().saturating_sub(CONTACTS_RECENTS_MS);
        let mut liste: Vec<(u64, Contact)> = Vec::new();
        for c in self.contacts()? {
            if let Some(t) = self.contact_ajoute_le(&c.cle)?.filter(|t| *t >= limite) {
                liste.push((t, c));
            }
        }
        liste.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(liste.into_iter().map(|(_, c)| c).collect())
    }

    /// Forgets my private notes about a contact I remove.
    pub(crate) fn oublier_notes_contact(&mut self, cle: &CleAuteur) -> Resultat<()> {
        for prefixe in [PREFIXE_ETIQUETTES, PREFIXE_AJOUT, PREFIXE_CLASSE] {
            self.depot.definir_reglage(&format!("{prefixe}{}", cle.hex()), None)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::depot::StockageMemoire;
    use crate::regler_heure_simulee;

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.5, 6.6).unwrap()
    }

    fn ajouter(a: &mut Compte, b: &Compte) {
        a.ajouter_invitation(&b.invitation_brute(None).unwrap()).unwrap();
    }

    #[test]
    fn hashtags_prives_pour_pro_et_connaissances() {
        let (mut alice, bob, carole) = (compte("Alice"), compte("Bob"), compte("Carole"));
        ajouter(&mut alice, &bob);
        ajouter(&mut alice, &carole);
        let e = alice
            .definir_etiquettes(&bob.cle(), &["#Plombier".into(), "plombier".into(), " #Chorale ".into(), "#".into()])
            .unwrap();
        assert_eq!(e, vec!["plombier", "chorale"]);
        alice.classer(&carole.cle(), Some(Groupe::Pro), 2).unwrap();
        alice.definir_etiquettes(&carole.cle(), &["plombier".into()]).unwrap();
        assert_eq!(alice.etiquettes_utilisees().unwrap()[0], ("plombier".to_string(), 2));
        assert_eq!(alice.contacts_etiquetes("#PLOMBIER").unwrap().len(), 2);
        // Family: no hashtags (and the old ones are not shown).
        alice.classer(&carole.cle(), Some(Groupe::Famille), 1).unwrap();
        assert!(alice.etiquettes(&carole.cle()).unwrap().is_empty());
        assert!(alice.definir_etiquettes(&carole.cle(), &["x".into()]).is_err());
        let trop: Vec<String> = (0..=ETIQUETTES_PAR_CONTACT_MAX).map(|i| format!("t{i}")).collect();
        assert!(alice.definir_etiquettes(&bob.cle(), &trop).is_err());
        // Never sent: Bob's view of Alice carries nothing of it.
        let reponse = alice.repondre(&bob.demande(alice.cle(), b"s", b"c").unwrap(), b"s", b"c");
        assert!(!format!("{reponse:?}").contains("plombier"));
    }

    #[test]
    fn contacts_recents_et_a_classer() {
        let debut = 1_900_000_000_000;
        regler_heure_simulee(Some(debut));
        let (mut alice, bob, carole) = (compte("Alice"), compte("Bob"), compte("Carole"));
        ajouter(&mut alice, &bob);
        regler_heure_simulee(Some(debut + 1000));
        ajouter(&mut alice, &carole);
        let recents: Vec<String> = alice.contacts_recents().unwrap().into_iter().map(|c| c.nom).collect();
        assert_eq!(recents, vec!["Carole", "Bob"]);
        assert!(alice.contact_a_classer(&bob.cle()).unwrap());
        alice.classer(&bob.cle(), Some(Groupe::Voisins), 2).unwrap();
        assert!(!alice.contact_a_classer(&bob.cle()).unwrap());
        regler_heure_simulee(Some(debut + CONTACTS_RECENTS_MS + 2000));
        assert!(alice.contacts_recents().unwrap().is_empty());
        alice.retirer_contact(&carole.cle()).unwrap();
        assert!(alice.contact_ajoute_le(&carole.cle()).unwrap().is_none());
        regler_heure_simulee(None);
    }
}
