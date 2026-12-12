//! End-to-end: a community mailbox carries a buyer's message to a seller who are not contacts
//! and share no contact, and the seller's answer back (same machine, no relay).

use std::time::Duration;

use noeud::{BoiteCommunautaire, Mode, Noeud, ouvrir_stockage};
use noyau::points::{BrouillonPoint, GenrePoint};
use noyau::Compte;

const URL: &str = "https://boite.tilleul-bourg.ch";

async fn noeud(dossier: &std::path::Path, nom: &str, points: i64) -> Noeud {
    let mut compte = Compte::creer(ouvrir_stockage(dossier).unwrap(), nom, 46.52, 6.63).unwrap();
    compte.regler_points_simulation(points).unwrap();
    let noeud = Noeud::demarrer(compte, dossier, Mode::Local, None).await.unwrap();
    noeud.attendre_en_ligne(Duration::from_secs(3)).await;
    noeud
}

#[tokio::test(flavor = "multi_thread")]
async fn la_boite_communautaire_porte_les_messages_de_passage() {
    let (db, dv, da) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let boite = BoiteCommunautaire::demarrer(db.path(), URL, noyau::limites::ENVELOPPE_TRAVAIL_BITS, Mode::Local, None)
        .await
        .unwrap();
    boite.attendre_en_ligne(Duration::from_secs(3)).await;
    let annonce = noyau::AnnonceBoite::lire(&boite.annonce().unwrap().json(), URL).unwrap();

    let vendeuse = noeud(dv.path(), "Vendeuse", 30).await;
    let acheteur = noeud(da.path(), "Acheteur", 0).await;
    for n in [&vendeuse, &acheteur] {
        n.compte.lock().unwrap().definir_boite(URL, Some(&annonce.adresse)).unwrap();
    }
    let partage = {
        let mut b = BrouillonPoint::nouveau(
            "Vélo d'enfant",
            "16 pouces, 40 francs.",
            GenrePoint::Annonce {
                prix_centimes: Some(4000),
                don: false,
                pret: false,
            },
        );
        b.boites = vec![URL.into()];
        vendeuse.compte.lock().unwrap().creer_point(b).unwrap()
    };
    let id = partage.point.id();
    let cle_v = vendeuse.compte.lock().unwrap().cle();
    let cle_a = acheteur.compte.lock().unwrap().cle();

    // The seller's sync round publishes the point to its mailbox; anyone can read it back.
    vendeuse.synchroniser().await.unwrap();
    assert_eq!(boite.etat().unwrap().0, 1);
    let etat = acheteur.lire_dans_boite(URL, id).await.unwrap().unwrap();
    assert_eq!(etat.partage.point, partage.point);

    // The buyer scans the sticker and writes; the next sync round deposits the envelope.
    acheteur.compte.lock().unwrap().integrer_point(partage).unwrap();
    acheteur
        .compte
        .lock()
        .unwrap()
        .contacter_point(&id, "Le vélo est encore là ?")
        .unwrap();
    acheteur.synchroniser().await.unwrap();
    assert_eq!(boite.etat().unwrap().1, 1, "one sealed envelope waiting");

    // The seller collects it during her sync round: a passage contact appears.
    vendeuse.synchroniser().await.unwrap();
    {
        let v = vendeuse.compte.lock().unwrap();
        let p = v.passage(&cle_a).unwrap().expect("passage contact");
        assert!(p.mon_point);
        assert_eq!(v.conversation_passage(&cle_a).unwrap().len(), 1);
        assert!(!v.est_contact(&cle_a).unwrap(), "not a real contact");
    }
    vendeuse
        .compte
        .lock()
        .unwrap()
        .ecrire_passage(&cle_a, "Oui, passez samedi matin")
        .unwrap();
    vendeuse.synchroniser().await.unwrap();
    acheteur.synchroniser().await.unwrap();
    let fil = acheteur.compte.lock().unwrap().conversation_passage(&cle_v).unwrap();
    assert_eq!(fil.len(), 2, "the answer came back through the mailbox");
    assert!(!fil[1].de_moi);

    // The mailbox state survives a restart.
    boite.arreter().await.unwrap();
    let boite = BoiteCommunautaire::demarrer(db.path(), URL, 8, Mode::Local, None).await.unwrap();
    assert_eq!(boite.etat().unwrap(), (1, 2));
    boite.arreter().await.unwrap();
    for n in [vendeuse, acheteur] {
        n.arreter().await.unwrap();
    }
}
