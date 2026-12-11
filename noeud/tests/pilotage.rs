//! A linked computer remote-controls Alice's phone over the network (Iroh, no relay).

use std::time::Duration;

use noeud::{Mode, Noeud, Ordinateur, ouvrir_stockage};
use noyau::pilotage::DUREE_LIAISON_MS;
use noyau::{Audience, Commande, Compte, Droits, ReponsePilote};

#[tokio::test(flavor = "multi_thread")]
async fn l_ordinateur_lie_pilote_le_telephone() {
    let dossier = tempfile::tempdir().unwrap();
    let compte = Compte::creer(ouvrir_stockage(dossier.path()).unwrap(), "Alice Martin", 46.52, 6.63).unwrap();
    let telephone = Noeud::demarrer(compte, dossier.path(), Mode::Local, None)
        .await
        .unwrap();
    telephone.attendre_en_ligne(Duration::from_secs(3)).await;
    let ordi = Ordinateur::demarrer("Firefox sur Linux", Mode::Local).await.unwrap();

    // Not linked: nothing can be sent.
    assert!(ordi.envoyer(Commande::Etat).await.is_err());

    // The phone scans the code; the computer receives the confirmation and the address.
    let code = ordi.code_liaison().unwrap();
    telephone
        .accepter_liaison(&code, Droits::Complet, DUREE_LIAISON_MS)
        .await
        .unwrap();
    for _ in 0..50 {
        if ordi.liaison().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(ordi.liaison().expect("linked").nom_compte, "Alice Martin");

    // Publish from the computer: the post is signed and stored by the phone.
    let reponse = ordi
        .envoyer(Commande::Publier {
            texte: "Écrit depuis l'ordinateur".into(),
            fichier: None,
            relayable: true,
            audience: Audience::rayon(5),
        })
        .await
        .unwrap();
    assert!(matches!(reponse, ReponsePilote::Post(ref p) if p.de_moi), "{reponse:?}");
    assert_eq!(telephone.compte.lock().unwrap().mes_posts().unwrap().len(), 1);
    let ReponsePilote::Posts(fil) = ordi.envoyer(Commande::Fil { limite: 20 }).await.unwrap() else {
        panic!()
    };
    assert_eq!(fil[0].texte, "Écrit depuis l'ordinateur");

    // Unlinked from the phone: refused.
    let cle = telephone.compte.lock().unwrap().appareils_lies().unwrap()[0].cle_session;
    telephone.compte.lock().unwrap().delier_appareil(&cle).unwrap();
    assert!(matches!(
        ordi.envoyer(Commande::Etat).await.unwrap(),
        ReponsePilote::Refus(_)
    ));

    ordi.arreter().await.unwrap();
    telephone.arreter().await.unwrap();
}
