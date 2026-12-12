//! An assembly with the rotating presence QR (`noyau::seance`, points-tilo.md §10): the
//! organiser's device shows a code that changes every 30 s; people in the room scan it and
//! vote; a photo forwarded by chat to someone at home arrives too late; the result lists every
//! ballot, the headcount of the room and the ballots outside the members' roll.
//!
//! In the simulated world the ballot reaches the session device at once (the venue's local
//! network); the real transport (ephemeral endpoint, step 20) comes later.

use noyau::seance::{CodePresence, RefusBulletin, ResultatSeance, SessionAssemblee};
use noyau::{Erreur, Resultat};

use crate::{GenreEvenement, Monde};

/// The assembly running in the simulated world.
#[derive(Clone)]
pub struct Assemblee {
    pub organisateur: usize,
    pub session: SessionAssemblee,
    pub resultat: Option<ResultatSeance>,
    /// Who voted (people of the simulated world).
    pub votants: Vec<usize>,
}

/// What the interfaces show about the assembly.
#[derive(Clone, Debug, PartialEq)]
pub struct VueAssemblee {
    pub organisateur: usize,
    pub question: String,
    pub options: Vec<String>,
    pub code: String,
    pub bulletins: usize,
    pub hors_registre: usize,
    pub avec_registre: bool,
    pub votants: Vec<usize>,
    /// Once closed: votes per option, headcount, excess over it.
    pub voix: Option<Vec<u32>>,
    pub effectif: Option<u32>,
    pub exces: Option<u32>,
}

fn refus(t: &str) -> Erreur {
    Erreur::Refus(t.to_string())
}

impl Monde {
    /// `organisateur` opens an assembly for two hours. With `registre`, only the ballots of
    /// the organiser and their contacts (the members met during the year) count.
    pub fn ouvrir_assemblee(&mut self, organisateur: usize, question: &str, options: Vec<String>, registre: bool) -> Resultat<()> {
        self.verifier_actif(organisateur)?;
        let compte = self.compte(organisateur);
        let roll = registre.then(|| {
            let mut cles: Vec<noyau::CleAuteur> = compte.contacts().unwrap_or_default().iter().map(|c| c.cle).collect();
            cles.push(compte.cle());
            cles
        });
        let session = SessionAssemblee::ouvrir(
            compte.identite(),
            question,
            options,
            noyau::maintenant_ms(),
            2 * 3600 * 1000,
            roll,
            None,
        )?;
        self.assemblee = Some(Assemblee {
            organisateur,
            session,
            resultat: None,
            votants: vec![],
        });
        let texte = format!(
            "{} ouvre une assemblée : « {question} ». L'écran de la salle affiche un QR qui change toutes les 30 s.",
            self.personnes[organisateur].prenom
        );
        self.noter(GenreEvenement::Publication, texte);
        Ok(())
    }

    /// The code on the room's screen right now.
    pub fn code_assemblee(&self) -> Resultat<String> {
        let a = self.assemblee.as_ref().ok_or_else(|| refus("aucune assemblée en cours"))?;
        a.session.code(noyau::maintenant_ms())
    }

    /// `personne` scans `code` (the screen now, or a forwarded photo) and votes; the ballot
    /// reaches the session device now.
    pub fn voter_assemblee_avec(&mut self, personne: usize, code: &str, choix: u8) -> Resultat<()> {
        self.verifier_actif(personne)?;
        if self.assemblee.as_ref().is_none_or(|a| a.resultat.is_some()) {
            return Err(refus("aucune assemblée en cours"));
        }
        let lu = CodePresence::decoder(code)?;
        let bulletin = self.compte_mut(personne).voter_seance(&lu, choix)?;
        let a = self.assemblee.as_mut().expect("checked above");
        let prenom = self.personnes[personne].prenom.clone();
        match a.session.recevoir(bulletin, noyau::maintenant_ms()) {
            Ok(()) => {
                a.votants.push(personne);
                self.noter(
                    GenreEvenement::Publication,
                    format!("{prenom} scanne l'écran de la salle et vote (bulletin signé, ouvert)."),
                );
                Ok(())
            }
            Err(e) => {
                let raison = match e {
                    RefusBulletin::JetonPerime => "code périmé : photo transférée ou trop tard",
                    RefusBulletin::DejaVote => "déjà voté",
                    RefusBulletin::HorsSeance => "hors de la séance",
                    RefusBulletin::AutreSeance => "code d'une autre séance",
                    RefusBulletin::Invalide => "bulletin invalide",
                };
                self.noter(GenreEvenement::Protection, format!("Bulletin de {prenom} refusé : {raison}."));
                Err(refus(raison))
            }
        }
    }

    /// Votes with the code on the screen right now (someone in the room).
    pub fn voter_assemblee(&mut self, personne: usize, choix: u8) -> Resultat<()> {
        let code = self.code_assemblee()?;
        self.voter_assemblee_avec(personne, &code, choix)
    }

    /// The organiser types the headcount and closes; every voter checks their ballot.
    pub fn cloturer_assemblee(&mut self, effectif: Option<u32>) -> Resultat<ResultatSeance> {
        let a = self.assemblee.as_ref().ok_or_else(|| refus("aucune assemblée en cours"))?;
        let r = a
            .session
            .cloturer(self.compte(a.organisateur).identite(), effectif, noyau::maintenant_ms())?;
        let seance = a.session.seance.clone();
        let votants = a.votants.clone();
        for v in votants {
            if self.compte(v).mon_bulletin_compte(&seance, &r)? == Some(false) {
                let texte = format!("{} : mon bulletin manque au résultat signé !", self.personnes[v].prenom);
                self.noter(GenreEvenement::Protection, texte);
            }
        }
        let mut texte = format!(
            "Résultat signé : {} bulletins ({}).",
            r.contenu.bulletins.len(),
            r.contenu.voix.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" / ")
        );
        if let Some(e) = r.exces() {
            texte.push_str(&format!(" {e} bulletin(s) de plus que de personnes comptées !"));
        }
        if r.contenu.hors_registre > 0 {
            texte.push_str(&format!(" {} hors registre, comptés à part.", r.contenu.hors_registre));
        }
        self.noter(GenreEvenement::Information, texte);
        if let Some(a) = self.assemblee.as_mut() {
            a.resultat = Some(r.clone());
        }
        Ok(r)
    }

    pub fn vue_assemblee(&self) -> Option<VueAssemblee> {
        let a = self.assemblee.as_ref()?;
        let s = &a.session.seance.contenu;
        Some(VueAssemblee {
            organisateur: a.organisateur,
            question: s.question.clone(),
            options: s.options.clone(),
            code: a.session.code(noyau::maintenant_ms()).unwrap_or_default(),
            bulletins: a.session.bulletins.len(),
            hors_registre: a.session.hors_registre(),
            avec_registre: s.registre.is_some(),
            votants: a.votants.clone(),
            voix: a.resultat.as_ref().map(|r| r.contenu.voix.clone()),
            effectif: a.resultat.as_ref().and_then(|r| r.contenu.effectif),
            exces: a.resultat.as_ref().and_then(|r| r.exces()),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::qui::*;
    use crate::Monde;

    /// The club's general meeting: members in the room vote, a photo forwarded to Hugo at home
    /// arrives too late, a stranger's key outside the roll is counted apart, the headcount
    /// flags the extra ballot.
    #[test]
    fn assemblee_avec_qr_tournant() {
        let mut m = Monde::nouveau();
        for p in [BOB, CAROLE, DAVID] {
            if !m.est_contact(ALICE, p) {
                m.rencontrer(ALICE, p).unwrap();
            }
        }
        m.ouvrir_assemblee(ALICE, "Nouveau local pour le club ?", vec!["Oui".into(), "Non".into()], true)
            .unwrap();
        let photo = m.code_assemblee().unwrap();
        for p in [BOB, CAROLE, DAVID] {
            m.voter_assemblee(p, 0).unwrap();
        }
        assert!(m.voter_assemblee(BOB, 1).is_err(), "once");
        // Three minutes later, Hugo at home votes with the forwarded photo.
        m.avancer(3 * 60_000);
        assert!(m.voter_assemblee_avec(HUGO, &photo, 1).is_err());
        // Farid is in the room but not on the roll: accepted, counted apart.
        m.voter_assemblee(FARID, 1).unwrap();
        let r = m.cloturer_assemblee(Some(3)).unwrap();
        assert_eq!(r.contenu.voix, vec![3, 0]);
        assert_eq!(r.contenu.hors_registre, 1);
        assert_eq!(r.exces(), Some(1), "4 ballots, 3 people counted");
        let v = m.vue_assemblee().unwrap();
        assert_eq!(v.votants.len(), 4);
        assert!(m.voter_assemblee(GAELLE, 0).is_err(), "closed");
    }
}
