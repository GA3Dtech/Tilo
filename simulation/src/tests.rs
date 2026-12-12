//! The guided-tour scenario, verified end to end.

use super::*;

fn textes(m: &Monde, p: usize) -> Vec<String> {
    m.fil(p, None).iter().map(|v| v.texte.clone()).collect()
}

fn a(m: &Monde, p: usize, debut: &str) -> bool {
    textes(m, p).iter().any(|t| t.starts_with(debut))
}

#[test]
fn la_visite_complete() {
    let mut m = Monde::nouveau();
    for (i, e) in scenario::ETAPES.iter().enumerate() {
        (e.action)(&mut m).unwrap_or_else(|err| panic!("step {} « {} »: {err}", i + 1, e.titre));
        verifier(&m, e.titre);
    }
}

fn verifier(m: &Monde, titre: &str) {
    match titre {
        "Des rencontres, et plusieurs parrains" => assert_eq!(m.parrains(BOB).len(), 2, "Bob has two sponsors"),
        "Ranger ses contacts par groupes" => {
            assert!(a(m, HUGO, "Repas de famille"));
            for p in [BOB, EMMA, FARID, GAELLE, DAVID] {
                assert!(
                    !a(m, p, "Repas de famille"),
                    "seul Hugo reçoit le message de famille ({p})"
                );
            }
        }
        "Les proches font l'algorithme" => {
            let v = m
                .fil(EMMA, None)
                .into_iter()
                .find(|v| v.texte.starts_with("Mon fils cherche"))
                .expect("Emma receives it through Bob's relay");
            assert_eq!(v.chaine, vec!["Bob Favre".to_string()]);
            assert!(!a(m, HUGO, "Mon fils cherche"));
        }
        "À la ronde, en kilomètres" => {
            assert!(a(m, BOB, "Je vends mon vélo") && a(m, EMMA, "Je vends mon vélo"));
            for p in [DAVID, FARID, GAELLE, HUGO] {
                assert!(!a(m, p, "Je vends mon vélo"), "outside the 5 km radius ({p})");
            }
            assert!(
                m.journal.iter().any(|e| e.texte.contains("nœud perso")),
                "le nœud perso a servi l'annonce"
            );
        }
        "Le relais d'un voisin reste local" => {
            assert!(a(m, CAROLE, "Je vends mon vélo"));
            assert!(!a(m, FARID, "Je vends mon vélo"), "the relay stays within the radius");
            let v = m
                .fil(CAROLE, None)
                .into_iter()
                .find(|v| v.texte.starts_with("Je vends"))
                .unwrap();
            assert!(v.confiance.contains("via Bob"), "{}", v.confiance);
        }
        "Autour de moi" => {
            let v = m
                .fil(CAROLE, Some(&[FILTRE_AUTOUR.to_string()]))
                .into_iter()
                .find(|v| v.texte.starts_with("Perdu un chat"))
                .expect("Carole receives the neighbourhood announcement");
            assert!(v.confiance.contains("Autour de moi"), "{}", v.confiance);
            assert!(!a(m, FARID, "Perdu un chat"));
        }
        "Modifier, suspendre" => {
            assert!(
                a(m, CAROLE, "Je vends mon vélo de ville, 60 francs"),
                "la modification suit le relais"
            );
            assert!(!a(m, CAROLE, "Je vends mon vélo de ville, 80"));
            assert!(!a(m, HUGO, "Repas de famille"), "post suspended");
        }
        "Restreindre, vraiment" => assert!(
            !a(m, DAVID, "Qui vient courir"),
            "restreint : la copie déjà reçue disparaît"
        ),
        "Tout mettre en pause d'un geste" => {
            assert!(!a(m, ALICE, "Atelier céramique"), "profile paused");
            assert!(m
                .contacts(ALICE)
                .iter()
                .any(|c| c.personne == Some(GAELLE) && c.en_pause));
        }
        "Les sujets : s'ouvrir, volontairement" => {
            let v = m
                .fil(FARID, None)
                .into_iter()
                .find(|v| v.texte.starts_with("Qui veut coder"))
                .expect("Farid receives it via #rust");
            assert!(v.confiance.contains("en ligne"), "{}", v.confiance);
            assert!(
                m.contacts(FARID).iter().any(|c| c.personne == Some(HUGO) && !c.en_vrai),
                "online contact"
            );
        }
        "Explorer les sujets" => {
            let sujets = m.explorer(FARID);
            assert_eq!(sujets[0].sujet, "potager", "{sujets:?}");
            assert_eq!(sujets[0].auteurs, 2);
            assert!(sujets[0].suivi);
            assert_eq!(m.apercu_sujet(DAVID, "potager").len(), 2);
            assert!(a(m, FARID, "Qui aurait des graines"));
        }
        "Les messages directs" => {
            let fil = m.conversation(BOB, ALICE);
            assert_eq!(fil.len(), 2);
            assert!(fil[0].de_moi && fil[0].recu);
            assert_eq!(m.conversations(BOB)[0].non_lus, 1);
        }
        "Mon réseau, et la famille sur la carte" => {
            let r = m.reseau(HUGO);
            let alice = r.noeuds.iter().find(|n| n.personne == Some(ALICE)).unwrap();
            assert!(alice.exacte.is_some(), "Hugo sees Alice precisely");
            let r = m.reseau(BOB);
            let alice = r.noeuds.iter().find(|n| n.personne == Some(ALICE)).unwrap();
            assert!(
                alice.exacte.is_none() && alice.approx.is_some(),
                "Bob, seulement la zone"
            );
        }
        "Signaler, et les parrains tranchent" => {
            assert!(a(m, EMMA, "Des tags sur l'abribus"), "the edited post comes back");
            assert!(!a(m, EMMA, "Les jeunes de la gare"));
            assert_eq!(m.dossiers[0].etat, EtatDossier::Modifie);
            assert_eq!(m.score(DAVID).sanctions.len(), 1);
        }
        "Un post déjà jugé n'est pas rejugé" => {
            assert!(!a(m, DAVID, "Les trottinettes"), "gone for David");
            let v = m
                .fil(EMMA, None)
                .into_iter()
                .find(|v| v.texte.starts_with("Les trottinettes"))
                .expect("Emma sees it");
            assert!(
                v.signale_par_proche && !v.peut_relayer,
                "Emma, proche de David, ne peut plus le relayer"
            );
        }
        "La rue centrale, et le temps fait le ménage" => {
            assert_eq!(
                textes(m, BOB),
                vec![
                    "Confitures maison, abricots du Valais, 6 francs le pot. #confiture",
                    "Je vends mon vélo de ville, 60 francs (prix baissé). #vélo"
                ],
                "seules les vitrines restent"
            );
            assert!(m.hebergements().is_empty(), "Carole's temporary hosting expired");
            let rue = m.rue_centrale(CAROLE);
            assert!(rue.iter().any(|v| v.personne == Some(ALICE) && !v.contact), "{rue:?}");
            assert!(rue.iter().any(|v| v.personne == Some(EMMA) && v.contact));
            assert_eq!(m.profil_de(BOB, ALICE).vitrine.len(), 1);
        }
        "Sauvegarder, au cas où" => {
            assert!(m.contacts(EMMA).len() >= 4, "contacts restored");
            assert!(a(m, EMMA, "Je vends mon vélo"), "close contacts' posts come back");
            assert!(a(m, EMMA, "Confitures maison"), "her showcase too");
            assert!(a(m, BOB, "Confitures maison"), "Bob recognises her: same key");
        }
        "L'appli sur l'ordinateur" => {
            assert!(
                a(m, BOB, "Écrit tranquillement depuis mon ordinateur"),
                "publié via le téléphone d'Alice"
            );
            assert!(m
                .conversation(BOB, ALICE)
                .iter()
                .any(|x| x.texte.starts_with("Merci pour samedi")));
            assert_eq!(m.appareils_lies(ALICE).len(), 1);
        }
        "Des points Tilo dans la rue" => {
            let p = m.points(GAELLE);
            let poussette = p.iter().find(|v| v.titre.starts_with("Poussette")).expect("Gaëlle scanned it");
            assert!(poussette.suivi);
            assert_eq!(poussette.retrait, Some(noyau::MotifRetrait::Vendu), "sold: the point is out");
            assert!(!m.est_contact(GAELLE, CAROLE), "no contact needed");
            assert!(m.points(HUGO).iter().any(|v| v.titre.starts_with("Chat perdu") && v.vivant));
        }
        "Partir, vraiment" => {
            assert!(
                m.fil(CAROLE, None).iter().all(|v| v.chaine.is_empty()),
                "le relais de Bob a disparu"
            );
            assert!(m.fil(ALICE, None).iter().all(|v| !v.auteur.starts_with("Bob")));
        }
        "Une photo, mais légère" => assert!(a(m, EMMA, "Le lac ce soir")),
        autre => panic!("step without verification: {autre}"),
    }
}

#[test]
fn moderation_independante_et_en_cascade() {
    let mut m = Monde::nouveau();
    // Bob and David sponsor each other: Bob cannot judge David.
    for (x, y) in [(ALICE, DAVID), (BOB, DAVID), (EMMA, DAVID), (EMMA, ALICE)] {
        m.rencontrer(x, y).unwrap();
    }
    m.parrainer(BOB, DAVID).unwrap();
    m.parrainer(DAVID, BOB).unwrap();
    m.parrainer(ALICE, DAVID).unwrap();
    m.publier(DAVID, "Insulte", None, true, Audience::tous()).unwrap();
    m.avancer(MINUTE);
    let id = m.post_qui_commence(EMMA, "Insulte").unwrap();
    m.signaler(EMMA, &id, "Insultant").unwrap();
    assert_eq!(
        m.dossiers[0].parrains,
        vec![ALICE],
        "Bob excluded: conflict of interest"
    );
    m.voter(ALICE, 1, Vote::Retirer).unwrap();
    assert_eq!(m.score(DAVID).sanctions[0].1, -SANCTION_RETRAIT);
    assert_eq!(
        m.score(BOB).sanctions[0].1,
        -SANCTION_PARRAIN,
        "guarantor held responsible too"
    );
    assert_eq!(m.score(ALICE).sanctions[0].1, -SANCTION_PARRAIN);
}

#[test]
fn ordinateur_lie_et_telephone_qui_dort() {
    let mut m = Monde::nouveau();
    assert!(m.piloter(noyau::Commande::Etat).is_err(), "not linked");
    m.lier_ordinateur(BOB, noyau::Droits::Lecture).unwrap();
    assert!(matches!(
        m.piloter(noyau::Commande::Etat),
        Ok(noyau::ReponsePilote::Etat(_))
    ));
    assert!(m.piloter(noyau::Commande::Pause(true)).is_err(), "read-only");
    m.regler_en_ligne(Monde::telephone_de(BOB), false);
    assert!(m.piloter(noyau::Commande::Etat).is_err(), "phone asleep");
    m.regler_en_ligne(Monde::telephone_de(BOB), true);
    let cle = m.appareils_lies(BOB)[0].cle_session;
    m.delier(BOB, &cle).unwrap();
    assert!(m.piloter(noyau::Commande::Etat).is_err(), "unlinked");
    m.fermer_onglet();
    assert!(m.ordinateur_lie_a().is_none());
}

#[test]
fn vitrine_selon_le_score() {
    let mut m = Monde::nouveau();
    let mut ids = vec![];
    for i in 0..7 {
        m.publier(HUGO, &format!("Objet {i}"), None, true, Audience::tous())
            .unwrap();
        m.avancer(MINUTE);
        ids.push(m.post_qui_commence(HUGO, &format!("Objet {i}")).unwrap());
    }
    // Hugo's score: 10 (daily cap) → « Pousse » (sprout) tier: 6 slots.
    for id in &ids[..6] {
        m.basculer_vitrine(HUGO, id).unwrap();
    }
    assert!(m.basculer_vitrine(HUGO, &ids[6]).is_err(), "showcase full for a sprout");
}

#[test]
fn le_monde_anime_demarre() {
    let m = Monde::anime();
    assert!(a(&m, BOB, "Je vends mon vélo"));
    assert!(!m.fil(EMMA, None).is_empty());
}

/// Proof of meeting without network: two scans, then B receives the countersigned meeting
/// with its first sync.
#[test]
fn rencontre_sans_reseau_completee_apres_une_synchro() {
    let mut m = Monde::nouveau();
    let sas = m.rencontrer_sans_reseau(ALICE, CAROLE).unwrap();
    assert_eq!(sas.len(), 4);
    let (ka, kc) = (m.compte(ALICE).cle(), m.compte(CAROLE).cle());
    assert!(m.compte(ALICE).contact(&kc).unwrap().unwrap().rencontre_prouvee());
    assert!(!m.compte(CAROLE).contact(&ka).unwrap().unwrap().rencontre_prouvee());
    assert!(m.compte(CAROLE).rencontre_en_attente(&ka).unwrap());
    m.avancer(MINUTE);
    assert!(m.compte(CAROLE).contact(&ka).unwrap().unwrap().rencontre_prouvee());
    assert!(!m.compte(CAROLE).rencontre_en_attente(&ka).unwrap());
    // Now Carole can be sponsored by Alice.
    m.parrainer(ALICE, CAROLE).unwrap();
}

#[test]
fn filtre_par_interets() {

    let mut m = Monde::nouveau();
    m.rencontrer(ALICE, EMMA).unwrap();
    m.publier(EMMA, "Semis de tomates #potager", None, true, Audience::tous())
        .unwrap();
    m.publier(EMMA, "Concert jeudi #musique", None, true, Audience::tous())
        .unwrap();
    m.avancer(MINUTE);
    m.definir_groupe_interets(ALICE, "Jardin", &["potager".into(), "compost".into()])
        .unwrap();
    let tags = m.groupes_interets(ALICE)[0].1.clone();
    let filtre = m.fil(ALICE, Some(&tags));
    assert_eq!(filtre.len(), 1);
    assert!(filtre[0].texte.contains("tomates"));
}

#[test]
fn photo_allegee() {
    let mut m = Monde::nouveau();
    let mut gif = Vec::new();
    {
        let (l, h) = (2400u16, 1600u16);
        let mut enc = ::gif::Encoder::new(&mut gif, l, h, &[0, 0, 0, 255, 255, 255]).unwrap();
        let pixels: Vec<u8> = (0..l as u32 * h as u32)
            .map(|i| ((i % l as u32) * 2 / l as u32) as u8)
            .collect();
        let mut frame = ::gif::Frame::default();
        frame.width = l;
        frame.height = h;
        frame.buffer = std::borrow::Cow::Owned(pixels);
        enc.write_frame(&frame).unwrap();
    }
    let publication = m.publier(ALICE, "Le lac", Some(&gif), true, Audience::tous()).unwrap();
    let media = publication.media.unwrap();
    assert!(media.octets <= noyau::limites::IMAGE_MAX_OCTETS);
    assert!(media.largeur <= noyau::limites::IMAGE_MAX_COTE);
}

#[test]
fn langues_et_publications_avancees() {
    use noyau::Langue;
    let mut m = Monde::anime();
    // Several languages in the feed; the filter keeps only the chosen ones.
    let langues: Vec<_> = m.fil(ALICE, None).iter().filter_map(|v| v.langue).collect();
    assert!(langues.contains(&Langue::Allemand) && langues.contains(&Langue::Francais));
    m.definir_filtre_langues(ALICE, &[Langue::Francais]).unwrap();
    assert!(m.fil(ALICE, None).iter().all(|v| v.langue == Some(Langue::Francais)));
    m.definir_filtre_langues(ALICE, &[]).unwrap();

    // Alice's votation reaches her neighbours; Bob votes; counts appear once closed.
    let votation = m
        .fil(BOB, None)
        .into_iter()
        .find(|v| matches!(v.genre, VueGenre::Votation(_)))
        .expect("Bob received the votation");
    m.voter_votation(BOB, &votation.id, 0).unwrap();
    m.voter_votation(EMMA, &votation.id, 2).unwrap();
    m.avancer(6 * JOUR);
    let vue = m.fil(BOB, None).into_iter().find(|v| v.id == votation.id).unwrap();
    let VueGenre::Votation(r) = vue.genre else { panic!() };
    assert!(r.cloturee);
    assert_eq!(r.voix, vec![1, 0, 1]);
    assert_eq!(r.mon_choix, Some(0));

    // Emma's discussion: replies are shown inside it, not as separate posts.
    let id = m
        .fil(CAROLE, None)
        .into_iter()
        .find(|v| matches!(v.genre, VueGenre::Discussion { .. }))
        .expect("Carole follows #potager")
        .id;
    m.repondre_discussion(CAROLE, &id, "J'apporte des courgettes !")
        .unwrap();
    m.avancer(MINUTE);
    assert!(m.fil(CAROLE, None).iter().all(|v| v.genre != VueGenre::Reponse));
    let VueGenre::Discussion { reponses, .. } = m.fil(CAROLE, None).into_iter().find(|v| v.id == id).unwrap().genre
    else {
        panic!()
    };
    assert_eq!(reponses.len(), 1);

    // Unlocks: a sprout cannot open a discussion.
    assert!(m.publier_discussion(HUGO, "Titre", "Texte", Audience::tous()).is_err());
}

/// Security brief P0-2: 21 accounts held by colluders, who all "meet" and sponsor each other
/// every day. Sponsorship alone must not open articles and votations (Tilleul, 100 points)
/// within 30 days. Before the fix they all reached Grand tilleul (300) on the first day.
#[test]
fn un_anneau_de_parrainage_ne_fabrique_pas_de_confiance() {
    use noyau::{regler_heure_simulee, Compte, Palier, StockageMemoire};
    const JOUR: u64 = 24 * 3600 * 1000;
    let debut = 1_900_000_000_000;
    regler_heure_simulee(Some(debut));
    let n = 21;
    let mut c: Vec<Compte> = (0..n)
        .map(|i| Compte::creer(Box::new(StockageMemoire::nouveau()), &format!("Faux {i}"), 46.5, 6.6).unwrap())
        .collect();
    fn deux(c: &mut [Compte], i: usize, j: usize) -> (&mut Compte, &mut Compte) {
        if i < j {
            let (a, b) = c.split_at_mut(j);
            (&mut a[i], &mut b[0])
        } else {
            let (a, b) = c.split_at_mut(i);
            (&mut b[0], &mut a[j])
        }
    }
    // Worst case: the ring really met (signed meetings between every pair).
    for i in 0..n {
        for j in (i + 1)..n {
            let (a, b) = deux(&mut c, i, j);
            noyau::rencontre::se_rencontrer(a, b).unwrap();
        }
    }
    for jour in 0..30u64 {
        regler_heure_simulee(Some(debut + jour * JOUR));
        for i in 0..n {
            for j in 0..n {
                if i == j {
                    continue;
                }
                let (parrain, filleul) = deux(&mut c, i, j);
                let inv = filleul.invitation_brute(None).unwrap();
                if let Ok(p) = parrain.parrainer(&inv) {
                    filleul.recevoir_parrainage(&p).unwrap();
                }
            }
        }
        for x in &c {
            assert!(
                x.score().unwrap().niveau() < Palier::Tilleul,
                "day {jour}: {} points from sponsorship alone",
                x.score().unwrap().points
            );
        }
    }
    regler_heure_simulee(None);
}
