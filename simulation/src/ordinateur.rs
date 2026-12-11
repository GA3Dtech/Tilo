//! L'ordinateur de la simulation : un navigateur qui pilote un téléphone lié,
//! avec le vrai protocole (`noyau::pilotage`) : code de liaison, ordres signés,
//! exécution et vérifications sur le téléphone. Seul le réseau est virtuel.

use noyau::pilotage::{AppareilLie, DUREE_LIAISON_MS};
use noyau::{ClientPilote, Commande, DemandeLiaison, Droits, Erreur, ReponsePilote, Resultat};

use crate::{GenreEvenement, GenreTransfert, Monde, Transfert};

/// Indice de l'ordinateur dans `Monde::appareils`.
pub const ORDINATEUR: usize = 10;

pub struct Navigateur {
    pub client: ClientPilote,
    /// Le code affiché à l'écran (en QR code), tant qu'il n'est pas lié.
    pub demande: DemandeLiaison,
    /// La personne dont le téléphone est piloté.
    pub lie_a: Option<usize>,
    pub droits: Droits,
}

impl Navigateur {
    pub fn nouveau() -> Self {
        let client = ClientPilote::nouveau("Navigateur de l'ordinateur");
        let demande = client.demande_liaison();
        Navigateur {
            client,
            demande,
            lie_a: None,
            droits: Droits::Complet,
        }
    }
}

impl Monde {
    /// Ce qu'affiche l'ordinateur pour être lié : le code et l'empreinte à comparer.
    pub fn code_ordinateur(&self) -> (String, String) {
        let d = &self.navigateur.demande;
        (d.encoder().unwrap_or_default(), d.empreinte())
    }

    pub fn ordinateur_lie_a(&self) -> Option<usize> {
        self.navigateur.lie_a
    }

    pub fn droits_ordinateur(&self) -> Droits {
        self.navigateur.droits
    }

    /// Le téléphone de `personne` scanne le code de l'ordinateur, et la personne accepte.
    pub fn lier_ordinateur(&mut self, personne: usize, droits: Droits) -> Resultat<()> {
        self.appliquer_heure();
        let tel = self.telephone(personne);
        if !self.appareils[tel].en_ligne {
            return Err(Erreur::Refus(
                "réveillez d'abord le téléphone pour scanner le code".into(),
            ));
        }
        // Une nouvelle page : le code est régénéré avec l'heure du monde.
        self.navigateur.demande = self.navigateur.client.demande_liaison();
        let demande = DemandeLiaison::decoder(&self.navigateur.demande.encoder()?)?;
        self.compte_mut(personne)
            .lier_appareil(&demande, droits, DUREE_LIAISON_MS)?;
        self.navigateur.lie_a = Some(personne);
        self.navigateur.droits = droits;
        self.appareils[ORDINATEUR].proprietaire = Some(personne);
        let n = self.personnes[personne].prenom.clone();
        let acces = if droits == Droits::Lecture {
            "en lecture seule"
        } else {
            "avec un accès complet"
        };
        self.noter(
            GenreEvenement::Appareil,
            format!("{n} scanne le code affiché sur l'ordinateur : le navigateur est lié à son téléphone {acces}, pour 30 jours. Les données restent sur le téléphone."),
        );
        self.transferts.push(Transfert {
            de: tel,
            vers: ORDINATEUR,
            genre: GenreTransfert::Pilotage,
            nombre: 1,
            tour: self.tour,
        });
        Ok(())
    }

    /// Fermer l'onglet : la clé de session est perdue, il faudra relier l'ordinateur.
    pub fn fermer_onglet(&mut self) {
        if let Some(p) = self.navigateur.lie_a {
            let n = self.personnes[p].prenom.clone();
            self.noter(
                GenreEvenement::Appareil,
                format!("{n} ferme l'onglet sur l'ordinateur : rien n'y reste. La liaison ne sert plus à rien sans la clé de session."),
            );
        }
        self.navigateur = Navigateur::nouveau();
        self.appareils[ORDINATEUR].proprietaire = None;
    }

    pub fn appareils_lies(&self, personne: usize) -> Vec<AppareilLie> {
        self.compte(personne).appareils_lies().unwrap_or_default()
    }

    pub fn delier(&mut self, personne: usize, cle: &noyau::CleAuteur) -> Resultat<()> {
        self.appliquer_heure();
        self.compte_mut(personne).delier_appareil(cle)?;
        let n = self.personnes[personne].prenom.clone();
        self.noter(
            GenreEvenement::Protection,
            format!("{n} délie l'ordinateur depuis son téléphone : il ne peut plus rien lire ni faire."),
        );
        Ok(())
    }

    /// Un ordre de l'ordinateur, exécuté par le téléphone lié s'il est joignable.
    pub fn piloter(&mut self, commande: Commande) -> Resultat<ReponsePilote> {
        let personne = self
            .navigateur
            .lie_a
            .ok_or_else(|| Erreur::Refus("ordinateur pas encore lié".into()))?;
        self.appliquer_heure();
        let tel = self.telephone(personne);
        if self.personnes[personne].debranchee || !self.appareils[tel].en_ligne || !self.appareils[ORDINATEUR].en_ligne
        {
            return Err(Erreur::Refus(
                "téléphone injoignable : il doit être allumé et en ligne pour servir l'ordinateur".into(),
            ));
        }
        let ecrit = commande.ecrit();
        let description = decrire(&commande);
        let ordre = self.navigateur.client.ordre(commande)?;
        let reponse = self.compte_mut(personne).executer(&ordre);
        if let ReponsePilote::Refus(raison) = &reponse {
            return Err(Erreur::Refus(raison.clone()));
        }
        if ecrit {
            self.transferts.push(Transfert {
                de: ORDINATEUR,
                vers: tel,
                genre: GenreTransfert::Pilotage,
                nombre: 1,
                tour: self.tour,
            });
            let n = self.personnes[personne].prenom.clone();
            self.noter(
                GenreEvenement::Appareil,
                format!("Depuis l'ordinateur, {n} {description}. L'ordre est signé par le navigateur, puis vérifié et exécuté par son téléphone."),
            );
        }
        Ok(reponse)
    }
}

fn decrire(c: &Commande) -> String {
    match c {
        Commande::Publier { texte, .. } => format!("publie « {} »", texte.chars().take(50).collect::<String>()),
        Commande::Relayer { .. } => "relaie un post".into(),
        Commande::Modifier { .. } => "modifie un post".into(),
        Commande::Suspendre { oui: true, .. } => "suspend un post".into(),
        Commande::Suspendre { .. } => "réactive un post".into(),
        Commande::Supprimer { .. } => "supprime un post".into(),
        Commande::BasculerVitrine { .. } => "change sa vitrine".into(),
        Commande::Pause(true) => "met son profil en pause".into(),
        Commande::Pause(false) => "réactive son profil".into(),
        Commande::Classer { .. } => "range un contact".into(),
        Commande::EnvoyerMessage { .. } => "envoie un message".into(),
        _ => "consulte".into(),
    }
}
