//! Nouveautés de la 0.4 côté simulation : messages directs, rue centrale et vitrines,
//! quartier, carte du réseau, explorateur de sujets, score d'expérience, sauvegarde.

use noyau::{geohash, Compte, Erreur, Groupe, LienReseau, Resultat, StockageMemoire};

use crate::{de, pluriel, GenreEvenement, Monde, VuePost, MINUTE};

/// Points retirés quand les parrains retirent un post, ou exigent une modification.
pub const SANCTION_RETRAIT: i64 = 25;
pub const SANCTION_MODIFICATION: i64 = 10;
/// Points retirés à chaque parrain quand son filleul voit un post retiré.
pub const SANCTION_PARRAIN: i64 = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct VueConversation {
    pub personne: Option<usize>,
    pub nom: String,
    pub dernier: Option<String>,
    pub dernier_de_moi: bool,
    pub heure: Option<u64>,
    pub non_lus: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueMessage {
    pub de_moi: bool,
    pub texte: String,
    pub heure: u64,
    /// Pour mes messages : déjà parti chez le destinataire ?
    pub recu: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueVitrine {
    pub nom: String,
    pub personne: Option<usize>,
    pub ville: String,
    pub contact: bool,
    pub posts: Vec<VuePost>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueProfil {
    pub nom: String,
    pub ville: String,
    pub contact: bool,
    pub confiance: String,
    pub vitrine: Vec<VuePost>,
    pub actuels: Vec<VuePost>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueNoeud {
    pub nom: String,
    pub personne: Option<usize>,
    pub moi: bool,
    pub contact: bool,
    pub groupe: Option<Groupe>,
    pub niveau: u8,
    /// Centre de la zone de 5 km (latitude, longitude).
    pub approx: Option<(f64, f64)>,
    /// Position exacte, seulement si cette personne me la partage (famille).
    pub exacte: Option<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueReseau {
    pub noeuds: Vec<VueNoeud>,
    /// (indice de, indice vers, parrainage ?, rencontré·e en vrai ?)
    pub liens: Vec<(usize, usize, bool, bool)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueSujet {
    pub sujet: String,
    pub auteurs: usize,
    pub posts: usize,
    /// Publications des dernières 24 heures : ce qui monte.
    pub recents: usize,
    pub suivi: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueApercu {
    pub auteur: String,
    pub ville: String,
    pub texte: String,
    pub parrains: Vec<String>,
    pub contact: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VueScore {
    pub points: i64,
    pub palier: String,
    pub bloque_jours: Option<u64>,
    pub sanctions: Vec<(String, i64)>,
    /// Posts qu'on peut garder en vitrine à ce palier.
    pub capacite_vitrine: usize,
    pub en_vitrine: usize,
}

impl Monde {
    fn verifier_present(&self, p: usize) -> Resultat<()> {
        if self.personnes[p].debranchee {
            return Err(Erreur::Refus(format!(
                "{} a quitté le réseau",
                self.personnes[p].prenom
            )));
        }
        Ok(())
    }

    // --- Messages directs ---

    pub fn envoyer_message(&mut self, de_qui: usize, a: usize, texte: &str) -> Resultat<()> {
        self.verifier_present(de_qui)?;
        self.appliquer_heure();
        let cle = self.compte(a).cle();
        self.compte_mut(de_qui).envoyer_message(&cle, texte)?;
        let (d, x) = (self.personnes[de_qui].prenom.clone(), self.personnes[a].prenom.clone());
        self.noter(
            GenreEvenement::Message,
            format!(
                "{d} écrit à {x}. Le message attend sur l'appareil {} que celui {} vienne le chercher.",
                de(&d),
                de(&x)
            ),
        );
        Ok(())
    }

    pub fn conversations(&self, personne: usize) -> Vec<VueConversation> {
        let compte = self.compte(personne);
        compte
            .conversations()
            .unwrap_or_default()
            .into_iter()
            .map(|c| VueConversation {
                personne: self.personne_de_cle(&c.contact.cle),
                nom: c.contact.nom.clone(),
                dernier_de_moi: c.dernier.as_ref().is_some_and(|m| m.contenu.de == compte.cle()),
                heure: c.dernier.as_ref().map(|m| m.contenu.horodatage),
                dernier: c.dernier.map(|m| m.contenu.texte),
                non_lus: c.non_lus,
            })
            .collect()
    }

    pub fn conversation(&self, personne: usize, avec: usize) -> Vec<VueMessage> {
        let moi = self.compte(personne).cle();
        let cle = self.compte(avec).cle();
        let chez_lui = self.compte(avec).conversation(&moi).unwrap_or_default();
        self.compte(personne)
            .conversation(&cle)
            .unwrap_or_default()
            .into_iter()
            .map(|m| VueMessage {
                de_moi: m.contenu.de == moi,
                recu: chez_lui.iter().any(|x| x.signature == m.signature),
                texte: m.contenu.texte,
                heure: m.contenu.horodatage,
            })
            .collect()
    }

    pub fn marquer_lu(&mut self, personne: usize, avec: usize) {
        let cle = self.compte(avec).cle();
        self.appliquer_heure();
        let _ = self.compte_mut(personne).marquer_lu(&cle);
    }

    pub fn non_lus(&self, personne: usize) -> usize {
        self.compte(personne)
            .conversations()
            .unwrap_or_default()
            .iter()
            .map(|c| c.non_lus)
            .sum()
    }

    // --- Quartier ---

    pub fn suivre_quartier(&mut self, personne: usize, rayon_km: Option<u16>) -> Resultat<()> {
        self.appliquer_heure();
        self.compte_mut(personne).suivre_quartier(rayon_km)?;
        let n = self.personnes[personne].prenom.clone();
        let texte = match rayon_km {
            Some(r) => format!("{n} suit « Autour de moi » ({r} km) : les posts publiés « à la ronde » par des voisins parrainés lui arrivent, même sans les connaître."),
            None => format!("{n} ne suit plus « Autour de moi »."),
        };
        self.noter(GenreEvenement::Sujet, texte);
        Ok(())
    }

    pub fn quartier(&self, personne: usize) -> Option<u16> {
        self.compte(personne).quartier().ok().flatten()
    }

    // --- Vitrines ---

    pub fn rue_centrale(&self, personne: usize) -> Vec<VueVitrine> {
        let compte = self.compte(personne);
        compte
            .rue_centrale()
            .unwrap_or_default()
            .into_iter()
            .map(|v| {
                let p = self.personne_de_cle(&v.auteur);
                VueVitrine {
                    nom: v.nom,
                    ville: p.map(|p| self.personnes[p].ville.clone()).unwrap_or_default(),
                    personne: p,
                    contact: v.contact,
                    posts: v
                        .posts
                        .iter()
                        .filter_map(|post| self.vue_post(personne, post))
                        .collect(),
                }
            })
            .collect()
    }

    /// La page d'une personne : sa vitrine et ses posts actuels que je peux voir.
    pub fn profil_de(&self, personne: usize, cible: usize) -> VueProfil {
        let compte = self.compte(personne);
        let cle = self.compte(cible).cle();
        let posts = compte.posts_de(&cle).unwrap_or_default();
        let (vitrine, actuels): (Vec<_>, Vec<_>) = posts.iter().partition(|p| compte.en_vitrine(p).unwrap_or(false));
        let vues = |liste: Vec<&noyau::Post>| -> Vec<VuePost> {
            liste.into_iter().filter_map(|p| self.vue_post(personne, p)).collect()
        };
        let confiance = posts
            .first()
            .and_then(|p| self.vue_post(personne, p))
            .map(|v| v.confiance)
            .unwrap_or_else(|| {
                if compte.est_contact(&cle).unwrap_or(false) {
                    "Contact direct".into()
                } else {
                    "Inconnu·e".into()
                }
            });
        VueProfil {
            nom: self.personnes[cible].nom.clone(),
            ville: self.personnes[cible].ville.clone(),
            contact: compte.est_contact(&cle).unwrap_or(false),
            confiance,
            vitrine: vues(vitrine),
            actuels: vues(actuels),
        }
    }

    // --- Réseau et positions ---

    pub fn partager_position(&mut self, personne: usize, niveau_famille: Option<u8>) -> Resultat<()> {
        self.appliquer_heure();
        self.compte_mut(personne).partager_position(niveau_famille)?;
        let n = self.personnes[personne].prenom.clone();
        let texte = match niveau_famille {
            Some(1) => format!("{n} partage sa position exacte avec sa famille proche (niveau 1)."),
            Some(k) => format!("{n} partage sa position exacte avec sa famille jusqu'au niveau {k}."),
            None => format!(
                "{n} arrête de partager sa position exacte : elle disparaît chez ses proches au prochain échange."
            ),
        };
        self.noter(GenreEvenement::Protection, texte);
        Ok(())
    }

    pub fn partage_position(&self, personne: usize) -> Option<u8> {
        self.compte(personne).partage_position().ok().flatten()
    }

    pub fn reseau(&self, personne: usize) -> VueReseau {
        let compte = self.compte(personne);
        let r = compte.reseau().unwrap_or_default();
        let noeuds: Vec<VueNoeud> = r
            .noeuds
            .iter()
            .map(|n| {
                let exacte = if n.moi {
                    compte.ma_position().ok().flatten()
                } else {
                    compte.position_de(&n.cle).ok().flatten()
                };
                VueNoeud {
                    nom: n.nom.clone(),
                    personne: self.personne_de_cle(&n.cle),
                    moi: n.moi,
                    contact: n.contact,
                    groupe: n.groupe,
                    niveau: n.niveau,
                    approx: n.lat_lon,
                    exacte: exacte.map(|p| (p.lat, p.lon)),
                }
            })
            .collect();
        let indice = |cle| r.noeuds.iter().position(|n| n.cle == cle);
        let liens = r
            .liens
            .iter()
            .filter_map(|(a, b, nature)| {
                let (parrainage, en_vrai) = match nature {
                    LienReseau::Parrainage => (true, true),
                    LienReseau::Contact { en_vrai } => (false, *en_vrai),
                };
                Some((indice(*a)?, indice(*b)?, parrainage, en_vrai))
            })
            .collect();
        VueReseau { noeuds, liens }
    }

    // --- Explorateur de sujets ---

    /// Les sujets publics du moment, du plus vivant au plus calme.
    /// Vraie appli : chaque appareil annonce ses sujets dans un salon « annuaire ».
    pub fn explorer(&self, personne: usize) -> Vec<VueSujet> {
        let suivis = self.sujets_suivis(personne);
        let mut sujets: Vec<VueSujet> = Vec::new();
        for auteur in 0..self.personnes.len() {
            if self.personnes[auteur].debranchee {
                continue;
            }
            let compte = self.compte(auteur);
            for s in compte.sujets_publies().unwrap_or_default() {
                let pubs = compte.publications_sujet(&s).unwrap_or_default();
                let recents = pubs
                    .iter()
                    .filter(|p| self.heure.saturating_sub(p.post.contenu.horodatage) < 24 * 60 * MINUTE)
                    .count();
                match sujets.iter_mut().find(|v| v.sujet == s) {
                    Some(v) => {
                        v.auteurs += 1;
                        v.posts += pubs.len();
                        v.recents += recents;
                    }
                    None => sujets.push(VueSujet {
                        suivi: suivis.contains(&s),
                        sujet: s,
                        auteurs: 1,
                        posts: pubs.len(),
                        recents,
                    }),
                }
            }
        }
        sujets.sort_by(|a, b| {
            (b.recents, b.auteurs, b.posts)
                .cmp(&(a.recents, a.auteurs, a.posts))
                .then(a.sujet.cmp(&b.sujet))
        });
        sujets
    }

    /// Un aperçu d'un sujet, sans le suivre : rien n'est gardé sur l'appareil.
    pub fn apercu_sujet(&self, personne: usize, sujet: &str) -> Vec<VueApercu> {
        let mut liste = Vec::new();
        for auteur in 0..self.personnes.len() {
            if self.personnes[auteur].debranchee {
                continue;
            }
            for p in self.compte(auteur).publications_sujet(sujet).unwrap_or_default() {
                if p.parrainages.is_empty() {
                    continue; // seuls les comptes parrainés publient sur un sujet
                }
                liste.push((
                    p.post.contenu.horodatage,
                    VueApercu {
                        auteur: p.post.contenu.nom_auteur.clone(),
                        ville: self.personnes[auteur].ville.clone(),
                        texte: p.post.contenu.texte.clone(),
                        parrains: p.parrainages.iter().map(|x| x.contenu.nom_parrain.clone()).collect(),
                        contact: auteur == personne || self.est_contact(personne, auteur),
                    },
                ));
            }
        }
        liste.sort_by_key(|(h, _)| std::cmp::Reverse(*h));
        liste.into_iter().map(|(_, v)| v).collect()
    }

    // --- Score ---

    pub fn score(&self, personne: usize) -> VueScore {
        self.appliquer_heure();
        let s = self.compte(personne).score().unwrap_or_default();
        VueScore {
            capacite_vitrine: s.capacite_vitrine(),
            en_vitrine: self.compte(personne).vitrine().map(|v| v.len()).unwrap_or(0),
            points: s.points,
            palier: s.palier().to_string(),
            bloque_jours: s
                .bloque()
                .then(|| s.bloque_jusqu_a.saturating_sub(self.heure).div_ceil(24 * 60 * MINUTE)),
            sanctions: s.sanctions.iter().map(|x| (x.motif.clone(), x.points)).collect(),
        }
    }

    // --- Sauvegarde ---

    /// Sauvegarde chiffrée sur la « clé USB » de la personne. Renvoie le fichier.
    pub fn sauvegarder(&mut self, personne: usize, phrase: &str) -> Resultat<Vec<u8>> {
        self.appliquer_heure();
        let octets = self.compte(personne).sauvegarder(phrase)?;
        self.sauvegardes[personne] = Some((octets.clone(), self.heure));
        let n = self.personnes[personne].prenom.clone();
        self.noter(
            GenreEvenement::Appareil,
            format!(
                "{n} sauvegarde ses données personnelles ({} chiffrés par sa phrase secrète) sur une clé USB.",
                crate::taille(octets.len())
            ),
        );
        Ok(octets)
    }

    pub fn sauvegarde_de(&self, personne: usize) -> Option<u64> {
        self.sauvegardes[personne].as_ref().map(|(_, h)| *h)
    }

    /// Perte du téléphone : un nouveau téléphone est remis en état avec la sauvegarde.
    /// Les posts des contacts reviennent à la synchronisation suivante.
    pub fn restaurer(&mut self, personne: usize, phrase: &str) -> Resultat<()> {
        self.verifier_present(personne)?;
        let (octets, _) = self.sauvegardes[personne]
            .clone()
            .ok_or_else(|| Erreur::Refus("aucune sauvegarde".into()))?;
        self.appliquer_heure();
        let compte = Compte::restaurer(Box::new(StockageMemoire::nouveau()), &octets, phrase)?;
        let contacts = compte.contacts()?.len();
        let tel = self.telephone(personne);
        self.appareils[tel].compte = Some(compte);
        self.appareils[tel].en_ligne = true;
        let n = self.personnes[personne].prenom.clone();
        self.noter(
            GenreEvenement::Appareil,
            format!(
                "{n} a perdu son téléphone. Sur le nouveau, la sauvegarde restaure son identité, {} et sa vitrine ; les posts de ses proches reviennent tout seuls.",
                pluriel(contacts, "contact", "contacts")
            ),
        );
        self.tour_de_synchro();
        Ok(())
    }

    /// Distance à vol d'oiseau entre deux zones (en km), pour l'interface.
    pub fn distance_zones(&self, a: usize, b: usize) -> Option<f64> {
        geohash::distance_km(&self.zone(a), &self.zone(b))
    }
}
