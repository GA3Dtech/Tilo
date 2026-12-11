//! Pilotage depuis un ordinateur : l'appli dédoublée dans un navigateur.
//!
//! Le principe est celui d'un « appareil lié » : le téléphone reste le seul à détenir
//! les données et la clé du compte. Le navigateur de l'ordinateur n'a qu'une **clé de
//! session**, créée à l'ouverture de la page et gardée en mémoire seulement.
//!
//! 1. **Liaison** : la page affiche un code (en QR code) qui contient sa clé de session.
//!    Le téléphone le scanne ; les deux affichent la même empreinte de six chiffres à
//!    comparer. Le téléphone enregistre l'appareil lié, avec des droits (lecture seule
//!    ou complet) et une date d'expiration.
//! 2. **Ordres signés** : chaque action de l'ordinateur est un ordre signé par la clé de
//!    session, avec un compteur qui ne fait que monter (pas de rejeu) et l'heure.
//! 3. **Exécution sur le téléphone** : le téléphone vérifie tout, exécute avec les
//!    mêmes règles que s'il était touché du doigt (c'est lui qui signe les posts et les
//!    messages), et renvoie seulement ce qu'il faut afficher. Rien n'est gardé dans le
//!    navigateur : fermer l'onglet efface tout.
//! 4. **Révocation** : depuis le téléphone, d'un geste ; l'ordre suivant est refusé.
//!
//! Le transport est laissé à l'appelant : Iroh (ALPN `tilleul/pilotage/0`) dans le
//! nœud, réseau virtuel dans la simulation. Le téléphone doit être allumé et en ligne.

use ed25519_dalek::{Signature, Signer, SigningKey};
use serde::{Deserialize, Serialize};

use crate::compte::Lien;
use crate::depot::Statut;
use crate::synchro::PREUVE_VALIDITE_MS;
use crate::{maintenant_ms, Audience, CleAuteur, Compte, Erreur, Groupe, Media, Post, Resultat};

const PREFIXE_LIAISON: &str = "lien1";
const PREFIXE_REGLAGE: &str = "appareil_lie:";
const DOMAINE: &[u8] = b"tilleul/pilotage/1";

/// Durée par défaut d'une liaison.
pub const DUREE_LIAISON_MS: u64 = 30 * 24 * 3600 * 1000;
/// Nombre maximal d'appareils liés en même temps.
pub const APPAREILS_LIES_MAX: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Droits {
    /// Lire le fil, les messages, les contacts, la rue : rien écrire.
    Lecture,
    /// Tout ce que permet le téléphone, sauf débrancher le compte, parrainer et
    /// gérer les appareils liés (réservés au téléphone, en main propre).
    Complet,
}

// --- Côté navigateur ---

/// Ce que la page affiche en QR code pour être liée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemandeLiaison {
    pub cle_session: CleAuteur,
    /// « Firefox sur Linux », pour s'y retrouver dans la liste des appareils liés.
    pub nom_appareil: String,
    pub horodatage: u64,
    /// Où joindre l'ordinateur pour lui confirmer la liaison (adresse Iroh), si réseau réel.
    pub adresse_reseau: Option<String>,
}

/// Envoyée par le téléphone à l'ordinateur une fois la liaison acceptée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfirmationLiaison {
    pub cle_session: CleAuteur,
    pub nom_compte: String,
    pub droits: Droits,
    /// Adresse réseau du téléphone, où envoyer les ordres.
    pub adresse_telephone: String,
}

impl DemandeLiaison {
    pub fn encoder(&self) -> Resultat<String> {
        Ok(format!(
            "{PREFIXE_LIAISON}{}",
            data_encoding::BASE64URL_NOPAD.encode(&postcard::to_stdvec(self)?)
        ))
    }

    pub fn decoder(texte: &str) -> Resultat<Self> {
        let corps = texte
            .trim()
            .strip_prefix(PREFIXE_LIAISON)
            .ok_or_else(|| Erreur::Refus("ce n'est pas un code de liaison".into()))?;
        let octets = data_encoding::BASE64URL_NOPAD
            .decode(corps.as_bytes())
            .map_err(|_| Erreur::Refus("code de liaison illisible".into()))?;
        Ok(postcard::from_bytes(&octets)?)
    }

    /// Six chiffres affichés des deux côtés, à comparer avant d'accepter.
    pub fn empreinte(&self) -> String {
        let h = blake3::hash(&self.cle_session.0);
        let n = u32::from_le_bytes([h.as_bytes()[0], h.as_bytes()[1], h.as_bytes()[2], 0]) % 1_000_000;
        format!("{:03} {:03}", n / 1000, n % 1000)
    }
}

/// La partie signée d'un ordre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuOrdre {
    pub session: CleAuteur,
    pub compteur: u64,
    pub horodatage: u64,
    pub commande: Commande,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrdreSigne {
    pub contenu: ContenuOrdre,
    pub signature: Signature,
}

/// La session du navigateur : une clé jetable, en mémoire seulement.
pub struct ClientPilote {
    cle: SigningKey,
    nom_appareil: String,
    compteur: u64,
}

impl ClientPilote {
    pub fn nouveau(nom_appareil: &str) -> Self {
        ClientPilote {
            cle: SigningKey::generate(&mut rand::rngs::OsRng),
            nom_appareil: nom_appareil.to_string(),
            compteur: 0,
        }
    }

    pub fn cle(&self) -> CleAuteur {
        CleAuteur(self.cle.verifying_key().to_bytes())
    }

    pub fn demande_liaison(&self) -> DemandeLiaison {
        self.demande_liaison_a(None)
    }

    /// Demande de liaison qui indique où joindre l'ordinateur (réseau réel).
    pub fn demande_liaison_a(&self, adresse_reseau: Option<String>) -> DemandeLiaison {
        DemandeLiaison {
            cle_session: self.cle(),
            nom_appareil: self.nom_appareil.clone(),
            horodatage: maintenant_ms(),
            adresse_reseau,
        }
    }

    pub fn ordre(&mut self, commande: Commande) -> Resultat<OrdreSigne> {
        self.compteur += 1;
        let contenu = ContenuOrdre {
            session: self.cle(),
            compteur: self.compteur,
            horodatage: maintenant_ms(),
            commande,
        };
        let signature = self.cle.sign(&message(&contenu)?);
        Ok(OrdreSigne { contenu, signature })
    }
}

fn message(contenu: &ContenuOrdre) -> Resultat<Vec<u8>> {
    let mut m = DOMAINE.to_vec();
    m.extend(postcard::to_stdvec(contenu)?);
    Ok(m)
}

// --- Ce qui circule ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Commande {
    Etat,
    Fil {
        limite: u32,
    },
    Publier {
        texte: String,
        /// Image ou GIF brut : c'est le téléphone qui l'allège.
        fichier: Option<Vec<u8>>,
        relayable: bool,
        audience: Audience,
    },
    Relayer {
        id: String,
        commentaire: String,
    },
    Modifier {
        id: String,
        texte: String,
    },
    Suspendre {
        id: String,
        oui: bool,
    },
    Supprimer {
        id: String,
    },
    BasculerVitrine {
        id: String,
    },
    Pause(bool),
    Contacts,
    Classer {
        cle: CleAuteur,
        groupe: Option<Groupe>,
        niveau: u8,
    },
    Conversations,
    Conversation {
        avec: CleAuteur,
    },
    EnvoyerMessage {
        a: CleAuteur,
        texte: String,
    },
    RueCentrale,
}

impl Commande {
    /// Cette commande change-t-elle quelque chose ?
    pub fn ecrit(&self) -> bool {
        !matches!(
            self,
            Commande::Etat
                | Commande::Fil { .. }
                | Commande::Contacts
                | Commande::Conversations
                | Commande::Conversation { .. }
                | Commande::RueCentrale
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtatPilote {
    pub nom: String,
    pub zone: String,
    pub en_pause: bool,
    pub parrains: Vec<String>,
    pub points: i64,
    pub palier: String,
    pub droits: Droits,
    pub non_lus: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostPilote {
    pub id: String,
    pub auteur: String,
    pub auteur_cle: CleAuteur,
    pub texte: String,
    pub media: Option<Media>,
    pub horodatage: u64,
    pub audience: String,
    pub confiance: String,
    pub de_moi: bool,
    /// Noms de ceux qui l'ont relayé, du plus proche de l'origine au plus récent.
    pub chaine: Vec<String>,
    pub commentaire: Option<String>,
    pub en_vitrine: bool,
    pub relayable: bool,
    pub peut_relayer: bool,
    pub suspendu: bool,
    pub en_moderation: bool,
    pub modifie: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactPilote {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub groupe: Option<Groupe>,
    pub niveau: u8,
    pub en_vrai: bool,
    pub en_pause: bool,
    pub parrains: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConversationPilote {
    pub cle: CleAuteur,
    pub nom: String,
    pub dernier: Option<String>,
    pub dernier_de_moi: bool,
    pub horodatage: Option<u64>,
    pub non_lus: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MessagePilote {
    pub de_moi: bool,
    pub texte: String,
    pub horodatage: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VitrinePilote {
    pub auteur: CleAuteur,
    pub nom: String,
    pub contact: bool,
    pub posts: Vec<PostPilote>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ReponsePilote {
    Etat(EtatPilote),
    Posts(Vec<PostPilote>),
    Post(PostPilote),
    Contacts(Vec<ContactPilote>),
    Conversations(Vec<ConversationPilote>),
    Messages(Vec<MessagePilote>),
    Rue(Vec<VitrinePilote>),
    Fait,
    Refus(String),
}

// --- Côté téléphone ---

/// Un ordinateur lié, tel que le téléphone s'en souvient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppareilLie {
    pub cle_session: CleAuteur,
    pub nom_appareil: String,
    pub droits: Droits,
    pub lie_le: u64,
    pub expire_le: u64,
    pub dernier_compteur: u64,
    pub derniere_activite: u64,
}

fn cle_reglage(cle: &CleAuteur) -> String {
    format!("{PREFIXE_REGLAGE}{}", cle.hex())
}

/// Texte de confiance affiché sur un post, comme dans l'appli.
pub fn decrire_confiance(c: &crate::Confiance) -> String {
    let prenoms: Vec<&str> = c.parrains.iter().map(|n| n.split(' ').next().unwrap_or(n)).collect();
    let parrains = if prenoms.is_empty() {
        String::new()
    } else {
        format!(" · parrainé·e par {}", prenoms.join(", "))
    };
    match &c.lien {
        Lien::Moi => format!("Vous{parrains}"),
        Lien::Contact => format!("Contact direct{parrains}"),
        Lien::ContactEnLigne => format!("Connu·e en ligne{parrains}"),
        Lien::ConnuVia(nom) => format!("Connu·e via {}", nom.split(' ').next().unwrap_or(nom)),
        Lien::ViaSujet(s) => format!("Inconnu·e · via #{s}{parrains}"),
        Lien::ViaQuartier => format!("Voisin·e · via « Autour de moi »{parrains}"),
        Lien::Inconnu => "Inconnu·e".into(),
    }
}

impl Compte {
    /// Le téléphone a scanné le code d'un ordinateur et l'utilisateur a accepté.
    pub fn lier_appareil(&mut self, demande: &DemandeLiaison, droits: Droits, duree_ms: u64) -> Resultat<AppareilLie> {
        if maintenant_ms().abs_diff(demande.horodatage) > 10 * 60 * 1000 {
            return Err(Erreur::Refus(
                "code de liaison périmé : rechargez la page sur l'ordinateur".into(),
            ));
        }
        let actifs = self.appareils_lies()?;
        if actifs.len() >= APPAREILS_LIES_MAX && !actifs.iter().any(|a| a.cle_session == demande.cle_session) {
            return Err(Erreur::Refus(format!(
                "déjà {APPAREILS_LIES_MAX} appareils liés : déliez-en un d'abord"
            )));
        }
        let maintenant = maintenant_ms();
        let lie = AppareilLie {
            cle_session: demande.cle_session,
            nom_appareil: demande.nom_appareil.chars().take(60).collect(),
            droits,
            lie_le: maintenant,
            expire_le: maintenant + duree_ms,
            dernier_compteur: 0,
            derniere_activite: maintenant,
        };
        self.enregistrer_lie(&lie)?;
        Ok(lie)
    }

    fn enregistrer_lie(&mut self, lie: &AppareilLie) -> Resultat<()> {
        self.depot
            .definir_reglage(&cle_reglage(&lie.cle_session), Some(&postcard::to_stdvec(lie)?))
    }

    /// Les ordinateurs liés encore valides (les expirés sont oubliés au passage).
    pub fn appareils_lies(&self) -> Resultat<Vec<AppareilLie>> {
        let maintenant = maintenant_ms();
        Ok(self
            .depot
            .reglages(PREFIXE_REGLAGE)?
            .into_iter()
            .filter_map(|(_, v)| postcard::from_bytes::<AppareilLie>(&v).ok())
            .filter(|a| a.expire_le > maintenant)
            .collect())
    }

    /// Délier un ordinateur : son ordre suivant sera refusé.
    pub fn delier_appareil(&mut self, cle_session: &CleAuteur) -> Resultat<()> {
        self.depot.definir_reglage(&cle_reglage(cle_session), None)
    }

    /// Vérifie et exécute un ordre venu d'un ordinateur lié. Ne renvoie jamais d'erreur :
    /// un refus est une réponse, avec sa raison.
    pub fn executer(&mut self, ordre: &OrdreSigne) -> ReponsePilote {
        match self.executer_ou_erreur(ordre) {
            Ok(r) => r,
            Err(e) => ReponsePilote::Refus(e.to_string()),
        }
    }

    fn executer_ou_erreur(&mut self, ordre: &OrdreSigne) -> Resultat<ReponsePilote> {
        let c = &ordre.contenu;
        let brut = self
            .depot
            .reglage(&cle_reglage(&c.session))?
            .ok_or_else(|| Erreur::Refus("cet ordinateur n'est pas lié (ou a été délié)".into()))?;
        let mut lie: AppareilLie = postcard::from_bytes(&brut)?;
        let maintenant = maintenant_ms();
        if lie.expire_le <= maintenant {
            self.delier_appareil(&c.session)?;
            return Err(Erreur::Refus("liaison expirée : liez à nouveau cet ordinateur".into()));
        }
        c.session
            .verifier(&message(c)?, &ordre.signature)
            .map_err(|_| Erreur::Refus("ordre mal signé".into()))?;
        if c.compteur <= lie.dernier_compteur {
            return Err(Erreur::Refus("ordre rejoué ou en retard".into()));
        }
        if maintenant.abs_diff(c.horodatage) > PREUVE_VALIDITE_MS {
            return Err(Erreur::Refus("ordre trop ancien".into()));
        }
        if c.commande.ecrit() && lie.droits == Droits::Lecture {
            return Err(Erreur::Refus("cet ordinateur est lié en lecture seule".into()));
        }
        lie.dernier_compteur = c.compteur;
        lie.derniere_activite = maintenant;
        self.enregistrer_lie(&lie)?;
        self.executer_commande(&c.commande, lie.droits)
    }

    fn executer_commande(&mut self, commande: &Commande, droits: Droits) -> Resultat<ReponsePilote> {
        Ok(match commande {
            Commande::Etat => {
                let score = self.score()?;
                let non_lus: usize = self.conversations()?.iter().map(|c| c.non_lus).sum();
                ReponsePilote::Etat(EtatPilote {
                    nom: self.identite.nom.clone(),
                    zone: self.identite.zone.clone(),
                    en_pause: self.en_pause()?,
                    parrains: self
                        .parrainages_recus()?
                        .iter()
                        .map(|p| p.contenu.nom_parrain.clone())
                        .collect(),
                    points: score.points,
                    palier: score.palier().to_string(),
                    droits,
                    non_lus: non_lus as u32,
                })
            }
            Commande::Fil { limite } => {
                let posts = self.fil((*limite).min(200) as usize)?;
                ReponsePilote::Posts(posts.iter().map(|p| self.vue_pilote(p)).collect::<Resultat<_>>()?)
            }
            Commande::Publier {
                texte,
                fichier,
                relayable,
                audience,
            } => {
                let post = self.publier(texte, fichier.as_deref(), *relayable, audience.clone())?;
                ReponsePilote::Post(self.vue_pilote(&post)?)
            }
            Commande::Relayer { id, commentaire } => {
                let original = self
                    .depot
                    .post(id)?
                    .ok_or_else(|| Erreur::Refus("post introuvable".into()))?;
                let relais = self.relayer(&original, commentaire)?;
                ReponsePilote::Post(self.vue_pilote(&relais)?)
            }
            Commande::Modifier { id, texte } => {
                let post = self.modifier(id, texte, None)?;
                ReponsePilote::Post(self.vue_pilote(&post)?)
            }
            Commande::Suspendre { id, oui } => {
                self.suspendre(id, *oui)?;
                ReponsePilote::Fait
            }
            Commande::Supprimer { id } => {
                self.retirer(id)?;
                ReponsePilote::Fait
            }
            Commande::BasculerVitrine { id } => {
                self.basculer_vitrine(id)?;
                ReponsePilote::Fait
            }
            Commande::Pause(oui) => {
                self.mettre_en_pause(*oui)?;
                ReponsePilote::Fait
            }
            Commande::Contacts => ReponsePilote::Contacts(
                self.contacts()?
                    .into_iter()
                    .map(|c| ContactPilote {
                        parrains: c.parrainages.iter().map(|p| p.contenu.nom_parrain.clone()).collect(),
                        cle: c.cle,
                        nom: c.nom,
                        zone: c.zone,
                        groupe: c.groupe,
                        niveau: c.niveau,
                        en_vrai: c.rencontre_en_vrai,
                        en_pause: c.en_pause,
                    })
                    .collect(),
            ),
            Commande::Classer { cle, groupe, niveau } => {
                self.classer(cle, *groupe, *niveau)?;
                ReponsePilote::Fait
            }
            Commande::Conversations => {
                let moi = self.cle();
                ReponsePilote::Conversations(
                    self.conversations()?
                        .into_iter()
                        .map(|c| ConversationPilote {
                            cle: c.contact.cle,
                            nom: c.contact.nom,
                            dernier_de_moi: c.dernier.as_ref().is_some_and(|m| m.contenu.de == moi),
                            horodatage: c.dernier.as_ref().map(|m| m.contenu.horodatage),
                            dernier: c.dernier.map(|m| m.contenu.texte),
                            non_lus: c.non_lus as u32,
                        })
                        .collect(),
                )
            }
            Commande::Conversation { avec } => {
                if droits == Droits::Complet {
                    self.marquer_lu(avec)?;
                }
                let moi = self.cle();
                ReponsePilote::Messages(
                    self.conversation(avec)?
                        .into_iter()
                        .map(|m| MessagePilote {
                            de_moi: m.contenu.de == moi,
                            texte: m.contenu.texte,
                            horodatage: m.contenu.horodatage,
                        })
                        .collect(),
                )
            }
            Commande::EnvoyerMessage { a, texte } => {
                self.envoyer_message(a, texte)?;
                self.marquer_lu(a)?;
                ReponsePilote::Fait
            }
            Commande::RueCentrale => {
                let mut rue = Vec::new();
                for v in self.rue_centrale()? {
                    rue.push(VitrinePilote {
                        auteur: v.auteur,
                        nom: v.nom,
                        contact: v.contact,
                        posts: v.posts.iter().map(|p| self.vue_pilote(p)).collect::<Resultat<_>>()?,
                    });
                }
                ReponsePilote::Rue(rue)
            }
        })
    }

    /// Ce que l'ordinateur affiche d'un post.
    pub fn vue_pilote(&self, post: &Post) -> Resultat<PostPilote> {
        let racine = post.racine();
        let de_moi = post.contenu.auteur == self.cle();
        let statut = if de_moi { self.statut(&post.id())? } else { None };
        Ok(PostPilote {
            id: post.id(),
            auteur: racine.contenu.nom_auteur.clone(),
            auteur_cle: racine.contenu.auteur,
            texte: racine.contenu.texte.clone(),
            media: racine.contenu.media.clone(),
            horodatage: post.contenu.horodatage,
            audience: racine.contenu.audience.decrire(),
            confiance: decrire_confiance(&self.confiance(post)?),
            de_moi,
            chaine: post.chaine_relais(),
            commentaire: post
                .est_relais()
                .then(|| post.contenu.texte.clone())
                .filter(|t| !t.is_empty()),
            en_vitrine: self.en_vitrine(post)?,
            relayable: racine.contenu.relayable,
            peut_relayer: !de_moi && self.peut_relayer(post).is_ok(),
            suspendu: statut == Some(Statut::Suspendu),
            en_moderation: statut == Some(Statut::Moderation),
            modifie: racine.contenu.remplace.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{regler_heure_simulee, StockageMemoire};

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap()
    }

    #[test]
    fn liaison_ordres_et_revocation() {
        let mut tel = compte("Alice");
        let mut ordi = ClientPilote::nouveau("Firefox sur Linux");
        // Le code passe par un QR code : on l'encode et le décode comme le ferait le téléphone.
        let code = ordi.demande_liaison().encoder().unwrap();
        let demande = DemandeLiaison::decoder(&code).unwrap();
        assert_eq!(demande.empreinte(), ordi.demande_liaison().empreinte());
        // Pas encore lié : refusé.
        let o = ordi.ordre(Commande::Etat).unwrap();
        assert!(matches!(tel.executer(&o), ReponsePilote::Refus(_)));
        tel.lier_appareil(&demande, Droits::Complet, DUREE_LIAISON_MS).unwrap();
        // Publier depuis l'ordinateur : c'est le téléphone qui signe.
        let o = ordi
            .ordre(Commande::Publier {
                texte: "Écrit depuis l'ordinateur".into(),
                fichier: None,
                relayable: true,
                audience: Audience::tous(),
            })
            .unwrap();
        let ReponsePilote::Post(p) = tel.executer(&o) else {
            panic!()
        };
        assert!(p.de_moi);
        assert_eq!(tel.mes_posts().unwrap()[0].contenu.auteur, tel.cle());
        // Rejouer le même ordre : refusé.
        assert!(matches!(tel.executer(&o), ReponsePilote::Refus(_)));
        // Un ordre falsifié : refusé.
        let mut faux = ordi.ordre(Commande::Pause(true)).unwrap();
        faux.contenu.commande = Commande::Supprimer { id: p.id.clone() };
        assert!(matches!(tel.executer(&faux), ReponsePilote::Refus(_)));
        let o = ordi.ordre(Commande::Fil { limite: 10 }).unwrap();
        let ReponsePilote::Posts(fil) = tel.executer(&o) else {
            panic!()
        };
        assert_eq!(fil.len(), 1);
        // Délié depuis le téléphone : l'ordre suivant est refusé.
        tel.delier_appareil(&ordi.cle()).unwrap();
        let o = ordi.ordre(Commande::Etat).unwrap();
        assert!(matches!(tel.executer(&o), ReponsePilote::Refus(_)));
    }

    #[test]
    fn lecture_seule_et_expiration() {
        let mut tel = compte("Alice");
        let mut ordi = ClientPilote::nouveau("Ordinateur de la bibliothèque");
        tel.lier_appareil(&ordi.demande_liaison(), Droits::Lecture, 3600 * 1000)
            .unwrap();
        let o = ordi.ordre(Commande::Etat).unwrap();
        assert!(matches!(tel.executer(&o), ReponsePilote::Etat(e) if e.droits == Droits::Lecture));
        let o = ordi.ordre(Commande::Pause(true)).unwrap();
        assert!(matches!(tel.executer(&o), ReponsePilote::Refus(r) if r.contains("lecture seule")));
        assert!(!tel.en_pause().unwrap());
        regler_heure_simulee(Some(maintenant_ms() + 2 * 3600 * 1000));
        let o = ordi.ordre(Commande::Etat).unwrap();
        assert!(matches!(tel.executer(&o), ReponsePilote::Refus(r) if r.contains("expirée")));
        assert!(tel.appareils_lies().unwrap().is_empty());
        regler_heure_simulee(None);
    }
}
