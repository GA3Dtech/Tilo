//! End-to-end proof of meeting over Iroh: one scan, both see the same digits, both confirm,
//! the meeting is signed by both. Two nodes on the same machine, no relay.

use std::time::Duration;

use noeud::{Mode, Noeud, ouvrir_stockage};
use noyau::Compte;

async fn noeud(dossier: &std::path::Path, nom: &str) -> Noeud {
    let compte = Compte::creer(ouvrir_stockage(dossier).unwrap(), nom, 46.52, 6.63).unwrap();
    let noeud = Noeud::demarrer(compte, dossier, Mode::Local, None).await.unwrap();
    noeud.attendre_en_ligne(Duration::from_secs(3)).await;
    noeud
}

/// The shower's side, as the app does while its code is displayed: wait for someone to scan
/// it, then confirm after comparing the digits.
async fn attendre_entrante(alice: &Noeud) -> noeud::RencontreEntrante {
    for _ in 0..100 {
        if let Some(e) = alice.rencontres_entrantes().into_iter().next() {
            return e;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("nobody scanned the code");
}

#[tokio::test(flavor = "multi_thread")]
async fn rencontre_en_un_scan_par_iroh() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let alice = noeud(da.path(), "Alice Martin").await;
    let bob = noeud(db.path(), "Bob Favre").await;
    let (cle_a, cle_b) = (
        alice.compte.lock().unwrap().cle(),
        bob.compte.lock().unwrap().cle(),
    );

    let code = alice.montrer_rencontre().unwrap();
    assert!(code.starts_with("rdv1"));
    let sortante = bob.scanner_rencontre(&code).await.unwrap();
    assert!(sortante.en_ligne);
    assert_eq!(sortante.apercu.nom, "Alice Martin");
    assert!(sortante.apercu.inconnu(), "new to Bob");

    let entrante = attendre_entrante(&alice).await;
    assert_eq!(entrante.apercu.cle, cle_b);
    assert_eq!(entrante.sas, sortante.sas, "same digits on both screens");
    assert_eq!(entrante.apercu.empreinte, cle_b.empreinte());

    // Bob confirms first; Alice's device waits for her own confirmation.
    let confirmation = tokio::spawn({
        let alice_cle = cle_a;
        async move { (bob.confirmer_rencontre(&alice_cle).await, bob) }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    alice.decider_rencontre(&cle_b, true).unwrap();
    let (rencontre, bob) = confirmation.await.unwrap();
    let rencontre = rencontre.unwrap();
    assert!(rencontre.entre(&cle_a, &cle_b));

    for (moi, autre) in [(&alice, cle_b), (&bob, cle_a)] {
        let contact = moi.compte.lock().unwrap().contact(&autre).unwrap().unwrap();
        assert_eq!(contact.rencontre.as_ref(), Some(&rencontre));
    }
    // Now they may vouch for each other.
    let inv_bob = bob.compte.lock().unwrap().invitation_brute(None).unwrap();
    let p = alice.compte.lock().unwrap().parrainer(&inv_bob).unwrap();
    bob.compte.lock().unwrap().recevoir_parrainage(&p).unwrap();
    // And they sync as contacts.
    alice.synchroniser().await.unwrap();

    // A refused meeting leaves no contact.
    let dc = tempfile::tempdir().unwrap();
    let carole = noeud(dc.path(), "Carole Dubois").await;
    let cle_c = carole.compte.lock().unwrap().cle();
    let code = alice.montrer_rencontre().unwrap();
    carole.scanner_rencontre(&code).await.unwrap();
    attendre_entrante(&alice).await;
    alice.decider_rencontre(&cle_c, false).unwrap();
    assert!(carole.confirmer_rencontre(&cle_a).await.is_err());
    assert!(!alice.compte.lock().unwrap().est_contact(&cle_c).unwrap());
    // Without an answer, Carole can still show her half (two-scan fallback).
    let demi = carole.code_rencontre_sans_reseau(&cle_a).unwrap();
    assert!(demi.starts_with("rdm1"));

    alice.arreter().await.unwrap();
    bob.arreter().await.unwrap();
    carole.arreter().await.unwrap();
}
