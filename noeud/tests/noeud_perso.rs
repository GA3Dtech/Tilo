//! End-to-end test of the personal node (Raspberry Pi) over Iroh, on one machine, no relay:
//! Alice pairs her node, then her posts reach Bob while her phone is off, and Bob's posts
//! reach her phone through her node while Bob's phone is off.

use std::path::Path;
use std::time::Duration;

use noeud::{Mode, Noeud, attendre_appairage, ouvrir_stockage};
use noyau::{Audience, Compte};

async fn demarrer(compte: Compte, dossier: &Path) -> Noeud {
    let noeud = Noeud::demarrer(compte, dossier, Mode::Local, None).await.unwrap();
    noeud.attendre_en_ligne(Duration::from_secs(3)).await;
    noeud
}

fn textes(noeud: &Noeud) -> Vec<String> {
    let mut t: Vec<String> = noeud
        .compte
        .lock()
        .unwrap()
        .fil(50)
        .unwrap()
        .iter()
        .map(|p| p.contenu.texte.clone())
        .collect();
    t.sort();
    t
}

#[tokio::test(flavor = "multi_thread")]
async fn le_noeud_perso_sert_et_collecte_quand_les_telephones_dorment() {
    let (da, db, dpi) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let alice = demarrer(
        Compte::creer(ouvrir_stockage(da.path()).unwrap(), "Alice", 46.52, 6.63).unwrap(),
        da.path(),
    )
    .await;
    let bob = demarrer(
        Compte::creer(ouvrir_stockage(db.path()).unwrap(), "Bob", 46.52, 6.63).unwrap(),
        db.path(),
    )
    .await;
    let (inv_a, inv_b) = (alice.invitation().unwrap(), bob.invitation().unwrap());
    alice.compte.lock().unwrap().ajouter_contact(&inv_b).unwrap();
    bob.compte.lock().unwrap().ajouter_contact(&inv_a).unwrap();
    alice
        .compte
        .lock()
        .unwrap()
        .publier("Avant le Pi", None, true, Audience::tous())
        .unwrap();

    // The Pi shows its code; Alice's phone "scans" it.
    let (envoi, reception) = tokio::sync::oneshot::channel();
    let chemin_pi = dpi.path().to_path_buf();
    let attente = tokio::spawn(async move {
        attendre_appairage(&chemin_pi, Mode::Local, None, |code| {
            envoi.send(code.to_string()).unwrap();
        })
        .await
    });
    let code = reception.await.unwrap();
    alice.appairer_noeud(&code).await.unwrap();
    let compte_pi = attente.await.unwrap().unwrap();
    assert_eq!(compte_pi.cle(), alice.compte.lock().unwrap().cle(), "same identity");
    let pi = demarrer(compte_pi, dpi.path()).await;
    assert!(pi.est_noeud_perso);
    assert_eq!(textes(&pi).len(), 1, "the pairing carried Alice's posts");

    // Alice publishes again and syncs with her node, then Bob learns about the node.
    alice
        .compte
        .lock()
        .unwrap()
        .publier("Avec le Pi", None, true, Audience::tous())
        .unwrap();
    alice.synchroniser().await.unwrap();
    bob.synchroniser().await.unwrap();
    let cle_alice = alice.compte.lock().unwrap().cle();
    assert_eq!(bob.compte.lock().unwrap().adresses_de(&cle_alice).unwrap().len(), 2);

    // Alice posts one last thing, hands it to her node, and turns her phone off.
    alice
        .compte
        .lock()
        .unwrap()
        .publier("Téléphone éteint", None, true, Audience::tous())
        .unwrap();
    alice.echanger_avec_noeud().await.unwrap();
    alice.arreter().await.unwrap();
    bob.synchroniser().await.unwrap();
    assert!(
        textes(&bob).contains(&"Téléphone éteint".to_string()),
        "served by the node while the phone is off: {:?}",
        textes(&bob)
    );

    // Bob writes while Alice's phone is off; her node fetches it; Bob turns his phone off.
    bob.compte
        .lock()
        .unwrap()
        .publier("Pour Alice", None, true, Audience::tous())
        .unwrap();
    pi.synchroniser().await.unwrap();
    bob.arreter().await.unwrap();

    // Alice's phone wakes up and gets Bob's post from her node.
    let alice = demarrer(Compte::ouvrir(ouvrir_stockage(da.path()).unwrap()).unwrap(), da.path()).await;
    alice.synchroniser().await.unwrap();
    assert!(
        textes(&alice).contains(&"Pour Alice".to_string()),
        "collected by the node: {:?}",
        textes(&alice)
    );
    alice.arreter().await.unwrap();
    pi.arreter().await.unwrap();
}
