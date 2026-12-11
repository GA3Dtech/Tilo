//! `noeud` : outil en ligne de commande pour tester le réseau, et programme
//! à faire tourner en continu sur un nœud perso (Raspberry Pi, PC).

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};
use noeud::{Mode, Noeud, ouvrir_stockage};
use noyau::{Audience, Cercle, Compte, Groupe, Post};

#[derive(Parser)]
#[command(version, about = "Nœud du réseau social local et de confiance")]
struct Cli {
    /// Dossier des données du compte.
    #[arg(long, default_value = "./donnees")]
    dossier: PathBuf,
    /// Réseau local seulement, sans relais (tests).
    #[arg(long)]
    local: bool,
    /// Port UDP fixe (utile sur un nœud perso).
    #[arg(long)]
    port: Option<u16>,
    #[command(subcommand)]
    commande: Commande,
}

#[derive(Subcommand)]
enum Commande {
    /// Crée le compte. Seule la zone de 5 km est gardée.
    Creer {
        #[arg(long)]
        nom: String,
        #[arg(long, allow_hyphen_values = true)]
        lat: f64,
        #[arg(long, allow_hyphen_values = true)]
        lon: f64,
    },
    /// Affiche votre invitation, à transmettre à un proche (QR code dans l'appli).
    Invitation,
    /// Ajoute un contact à partir de son invitation.
    Ajouter { invitation: String },
    /// Liste vos contacts.
    Contacts,
    /// Publie un post (500 caractères au plus), avec une image ou un GIF.
    Publier {
        texte: String,
        /// Image (JPEG, PNG, WebP) ou GIF : allégé automatiquement.
        #[arg(long)]
        fichier: Option<PathBuf>,
        /// Interdit aux autres de relayer ce post.
        #[arg(long)]
        non_relayable: bool,
        /// Réservé à un groupe jusqu'à un niveau, par ex. `famille:1` (répétable).
        #[arg(long = "groupe")]
        groupes: Vec<String>,
        /// À la ronde : seulement les contacts à moins de N km.
        #[arg(long)]
        rayon: Option<u16>,
        /// Publier aussi sur un sujet public (répétable).
        #[arg(long = "sujet")]
        sujets: Vec<String>,
    },
    /// Modifie un de vos posts (nouvelle version partout).
    Modifier { id: String, texte: String },
    /// Suspend un de vos posts (`--reactiver` pour l'afficher de nouveau).
    Suspendre {
        id: String,
        #[arg(long)]
        reactiver: bool,
    },
    /// Met tout votre profil en pause (`--reactiver` pour revenir).
    Pause {
        #[arg(long)]
        reactiver: bool,
    },
    /// Range un contact : `classer "Bob Favre" voisins 1`.
    Classer { nom: String, groupe: String, niveau: u8 },
    /// Relaie un post de votre fil (identifiant ou début d'identifiant affiché par `fil`).
    Relayer {
        id: String,
        #[arg(long, default_value = "")]
        commentaire: String,
    },
    /// Range un de vos posts dans votre vitrine, ou l'en retire.
    Vitrine { id: String },
    /// Affiche le fil.
    Fil {
        #[arg(long, default_value_t = 20)]
        nombre: usize,
    },
    /// Récupère une fois les posts de vos contacts.
    Synchroniser,
    /// Tourne en continu : sert vos posts et synchronise toutes les 30 s.
    Servir {
        #[arg(long, default_value_t = 30)]
        intervalle: u64,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let stockage = ouvrir_stockage(&cli.dossier)?;
    let mode = if cli.local { Mode::Local } else { Mode::Internet };

    if let Commande::Creer { nom, lat, lon } = &cli.commande {
        let compte = Compte::creer(stockage, nom, *lat, *lon)?;
        println!(
            "Compte créé : {} (zone {}, clé {})",
            compte.identite().nom,
            compte.identite().zone,
            compte.cle()
        );
        return Ok(());
    }
    let mut compte = Compte::ouvrir(stockage)?;

    match cli.commande {
        Commande::Creer { .. } => unreachable!(),
        Commande::Ajouter { invitation } => {
            let contact = compte.ajouter_contact(&invitation)?;
            println!("Contact ajouté : {} (zone {})", contact.nom, contact.zone);
        }
        Commande::Contacts => {
            for c in compte.contacts()? {
                println!("{}  zone {}  clé {}", c.nom, c.zone, c.cle);
            }
        }
        Commande::Publier {
            texte,
            fichier,
            non_relayable,
            groupes,
            rayon,
            sujets,
        } => {
            let octets = fichier.map(std::fs::read).transpose()?;
            let mut cercles = Vec::new();
            for g in groupes {
                let (nom, niveau) = g.split_once(':').unwrap_or((g.as_str(), "3"));
                cercles.push(Cercle {
                    groupe: groupe(nom)?,
                    niveau: niveau.parse()?,
                });
            }
            let sujets = sujets.iter().map(|s| noyau::normaliser_sujet(s)).collect();
            let audience = Audience {
                cercles,
                rayon_km: rayon,
                sujets,
            };
            let post = compte.publier(&texte, octets.as_deref(), !non_relayable, audience)?;
            println!(
                "Publié (n° {}, {} octets) {}",
                post.contenu.sequence,
                post.poids(),
                post.contenu
                    .media
                    .as_ref()
                    .map(|m| format!("{m:?}"))
                    .unwrap_or_default()
            );
        }
        Commande::Modifier { id, texte } => {
            let post = trouver(&compte, &id)?;
            compte.modifier(&post.id(), &texte, None)?;
            println!("Modifié : la nouvelle version remplacera l'ancienne chez vos contacts.");
        }
        Commande::Suspendre { id, reactiver } => {
            let post = trouver(&compte, &id)?;
            compte.suspendre(&post.id(), !reactiver)?;
            println!(
                "{}",
                if reactiver {
                    "Réactivé"
                } else {
                    "Suspendu : invisible pour les autres"
                }
            );
        }
        Commande::Pause { reactiver } => {
            compte.mettre_en_pause(!reactiver)?;
            println!(
                "{}",
                if reactiver {
                    "Profil réactivé"
                } else {
                    "Profil en pause : plus rien n'est visible"
                }
            );
        }
        Commande::Classer { nom, groupe: g, niveau } => {
            let contact = compte
                .contacts()?
                .into_iter()
                .find(|c| c.nom == nom)
                .ok_or_else(|| anyhow::anyhow!("aucun contact nommé {nom}"))?;
            compte.classer(&contact.cle, Some(groupe(&g)?), niveau)?;
            println!("{nom} rangé·e dans {g}, niveau {niveau}");
        }
        Commande::Relayer { id, commentaire } => {
            let post = trouver(&compte, &id)?;
            let relais = compte.relayer(&post, &commentaire)?;
            println!(
                "Relayé (relais {} sur {})",
                relais.profondeur(),
                noyau::limites::RELAIS_MAX
            );
        }
        Commande::Vitrine { id } => {
            let post = trouver(&compte, &id)?;
            let dedans = compte.basculer_vitrine(&post.id())?;
            println!(
                "{}",
                if dedans {
                    "En vitrine : ce post n'expirera pas"
                } else {
                    "Retiré de la vitrine"
                }
            );
        }
        Commande::Fil { nombre } => {
            compte.purger()?;
            for post in compte.fil(nombre)? {
                afficher(&post);
            }
        }
        Commande::Invitation => {
            let noeud = Noeud::demarrer(compte, &cli.dossier, mode, cli.port).await?;
            noeud.attendre_en_ligne(Duration::from_secs(10)).await;
            println!("{}", noeud.invitation()?);
            noeud.arreter().await?;
        }
        Commande::Synchroniser => {
            let noeud = Noeud::demarrer(compte, &cli.dossier, mode, cli.port).await?;
            noeud.attendre_en_ligne(Duration::from_secs(10)).await;
            let n = noeud.synchroniser().await?;
            println!("{n} nouveau(x) post(s)");
            noeud.arreter().await?;
        }
        Commande::Servir { intervalle } => {
            let noeud = Noeud::demarrer(compte, &cli.dossier, mode, cli.port).await?;
            noeud.attendre_en_ligne(Duration::from_secs(10)).await;
            println!(
                "Nœud en ligne ({}). Ctrl+C pour arrêter.",
                noeud.endpoint().id().fmt_short()
            );
            let mut minuteur = tokio::time::interval(Duration::from_secs(intervalle));
            loop {
                tokio::select! {
                    _ = minuteur.tick() => {
                        match noeud.synchroniser().await {
                            Ok(0) => {}
                            Ok(n) => println!("{n} nouveau(x) post(s)"),
                            Err(e) => eprintln!("synchro : {e:#}"),
                        }
                    }
                    _ = tokio::signal::ctrl_c() => break,
                }
            }
            noeud.arreter().await?;
        }
    }
    Ok(())
}

fn groupe(nom: &str) -> Result<Groupe> {
    Groupe::TOUS
        .iter()
        .copied()
        .find(|g| g.nom().eq_ignore_ascii_case(nom))
        .ok_or_else(|| anyhow::anyhow!("groupe inconnu : {nom} (famille, pro, voisins, connaissances)"))
}

fn trouver(compte: &Compte, debut: &str) -> Result<Post> {
    let mut trouves = compte
        .fil(usize::MAX)?
        .into_iter()
        .filter(|p| p.id().starts_with(debut));
    match (trouves.next(), trouves.next()) {
        (Some(p), None) => Ok(p),
        (None, _) => anyhow::bail!("aucun post ne commence par {debut}"),
        _ => anyhow::bail!("plusieurs posts commencent par {debut} : donnez plus de caractères"),
    }
}

fn afficher(post: &Post) {
    let id = post.id();
    let chaine = post.chaine_relais();
    if !chaine.is_empty() {
        println!("  ↻ relayé par {}", chaine.join(" → "));
    }
    let post = post.racine();
    let c = &post.contenu;
    let media = c
        .media
        .as_ref()
        .map(|m| {
            format!(
                "  [{:?} {}x{}, {} Ko]",
                m.type_media,
                m.largeur,
                m.hauteur,
                m.donnees.len() / 1024
            )
        })
        .unwrap_or_default();
    let relais = if c.relayable { "" } else { "  (non relayable)" };
    println!(
        "— {} ({}) [{}]{}{}\n  {}\n",
        c.nom_auteur,
        c.zone,
        &id[..8],
        media,
        relais,
        c.texte
    );
}
