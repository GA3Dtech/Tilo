//! Test de bout en bout : deux nœuds sur la même machine, sans relais.

use std::time::Duration;

use noeud::{Mode, Noeud, ouvrir_stockage};
use noyau::{Audience, Compte};

async fn noeud(dossier: &std::path::Path, nom: &str) -> Noeud {
    let compte = Compte::creer(ouvrir_stockage(dossier).unwrap(), nom, 46.52, 6.63).unwrap();
    let noeud = Noeud::demarrer(compte, dossier, Mode::Local, None).await.unwrap();
    noeud.attendre_en_ligne(Duration::from_secs(3)).await;
    noeud
}

#[tokio::test(flavor = "multi_thread")]
async fn bob_recupere_les_posts_d_alice_et_carol_est_refusee() {
    let (da, db, dc) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let alice = noeud(da.path(), "Alice Martin").await;
    let bob = noeud(db.path(), "Bob Favre").await;
    let carol = noeud(dc.path(), "Carol Inconnue").await;

    let inv_alice = alice.invitation().unwrap();
    let inv_bob = bob.invitation().unwrap();
    alice.compte.lock().unwrap().ajouter_contact(&inv_bob).unwrap();
    bob.compte.lock().unwrap().ajouter_contact(&inv_alice).unwrap();
    carol.compte.lock().unwrap().ajouter_contact(&inv_alice).unwrap();

    {
        let mut a = alice.compte.lock().unwrap();
        a.publier("Qui me prête une perceuse ?", None, true, Audience::rayon(5))
            .unwrap();
        a.publier("Réunion d'équipe à 8 h", None, false, Audience::tous())
            .unwrap();
    }

    assert_eq!(bob.synchroniser().await.unwrap(), 2);
    // Alice restreint Bob : ce qu'il a déjà reçu disparaît au prochain échange (manifeste).
    alice
        .compte
        .lock()
        .unwrap()
        .restreindre(&bob.compte.lock().unwrap().cle(), true)
        .unwrap();
    bob.synchroniser().await.unwrap();
    assert!(
        bob.compte.lock().unwrap().fil(10).unwrap().is_empty(),
        "restreint : copies effacées"
    );
    alice
        .compte
        .lock()
        .unwrap()
        .restreindre(&bob.compte.lock().unwrap().cle(), false)
        .unwrap();
    assert_eq!(
        bob.synchroniser().await.unwrap(),
        2,
        "restriction levée : les posts reviennent"
    );
    assert_eq!(bob.synchroniser().await.unwrap(), 0, "rien de neuf la deuxième fois");
    // Message direct d'Alice à Bob, transporté par la même synchronisation, via Iroh.
    let cle_bob = bob.compte.lock().unwrap().cle();
    let cle_alice = alice.compte.lock().unwrap().cle();
    alice
        .compte
        .lock()
        .unwrap()
        .envoyer_message(&cle_bob, "Tu passes samedi ?")
        .unwrap();
    bob.synchroniser().await.unwrap();
    let fil_dm = bob.compte.lock().unwrap().conversation(&cle_alice).unwrap();
    assert_eq!(fil_dm.len(), 1, "message direct reçu par le réseau");
    assert_eq!(fil_dm[0].contenu.texte, "Tu passes samedi ?");
    let fil = bob.compte.lock().unwrap().fil(10).unwrap();
    assert_eq!(fil.len(), 2);
    assert!(
        fil.iter().any(|p| !p.contenu.relayable),
        "le choix de relais voyage avec le post"
    );

    // Carol a l'invitation d'Alice, mais Alice ne l'a pas ajoutée : refus.
    assert_eq!(carol.synchroniser().await.unwrap(), 0);
    assert!(carol.compte.lock().unwrap().fil(10).unwrap().is_empty());

    for n in [alice, bob, carol] {
        n.arreter().await.unwrap();
    }
}
