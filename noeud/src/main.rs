//! `noeud`: command-line tool for testing the network, and a program to run
//! continuously on a personal node (Raspberry Pi, PC).

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};
use noeud::{Mode, Noeud, attendre_appairage, ouvrir_stockage};
use noyau::{Audience, Cercle, Compte, Depot, Groupe, Post};

#[derive(Parser)]
#[command(version, about = "Node of the local, trusted social network")]
struct Cli {
    /// Folder holding the account data.
    #[arg(long, default_value = "./donnees")]
    dossier: PathBuf,
    /// Local network only, no relay (tests).
    #[arg(long)]
    local: bool,
    /// Fixed UDP port (useful on a personal node).
    #[arg(long)]
    port: Option<u16>,
    #[command(subcommand)]
    commande: Commande,
}

#[derive(Subcommand)]
enum Commande {
    /// Creates the account. Only the 5 km zone is kept.
    Creer {
        #[arg(long)]
        nom: String,
        #[arg(long, allow_hyphen_values = true)]
        lat: f64,
        #[arg(long, allow_hyphen_values = true)]
        lon: f64,
    },
    /// Shows your online invitation (`inv2…`, valid 30 days): it creates an online contact
    /// only. To meet in person, use `rencontrer` / `scanner`.
    Invitation,
    /// Adds an online contact from their `inv2…` invitation.
    Ajouter { invitation: String },
    /// Meet in person: shows a meeting code (valid 10 minutes) and waits for someone to scan
    /// it; you confirm after comparing the 4 digits on both screens.
    Rencontrer,
    /// Meet in person: scans (pastes) someone's meeting code `rdv1…`, then confirm after
    /// comparing the 4 digits on both screens.
    Scanner { code: String },
    /// Lists your contacts.
    Contacts,
    /// Publishes a post (500 characters at most), with an image or a GIF.
    Publier {
        texte: String,
        /// Image (JPEG, PNG, WebP) or GIF: automatically slimmed down.
        #[arg(long)]
        fichier: Option<PathBuf>,
        /// Forbids others from relaying this post.
        #[arg(long)]
        non_relayable: bool,
        /// Restricted to a group up to a level, e.g. `famille:1` (repeatable).
        #[arg(long = "groupe")]
        groupes: Vec<String>,
        /// Radius: only contacts within N km.
        #[arg(long)]
        rayon: Option<u16>,
        /// Also publish on a public topic (repeatable).
        #[arg(long = "sujet")]
        sujets: Vec<String>,
    },
    /// Edits one of your posts (new version everywhere).
    Modifier { id: String, texte: String },
    /// Suspends one of your posts (`--reactiver` to show it again).
    Suspendre {
        id: String,
        #[arg(long)]
        reactiver: bool,
    },
    /// Pauses your whole profile (`--reactiver` to resume).
    Pause {
        #[arg(long)]
        reactiver: bool,
    },
    /// Files a contact: `classer "Bob Favre" voisins 1`.
    Classer { nom: String, groupe: String, niveau: u8 },
    /// Relays a post from your feed (identifier, or start of the identifier shown by `fil`).
    Relayer {
        id: String,
        #[arg(long, default_value = "")]
        commentaire: String,
    },
    /// Puts one of your posts in your showcase, or removes it.
    Vitrine { id: String },
    /// Shows the feed.
    Fil {
        #[arg(long, default_value_t = 20)]
        nombre: usize,
    },
    /// Fetches your contacts' posts once.
    Synchroniser,
    /// Turns this device (e.g. a Raspberry Pi) into the personal node of a phone: shows a QR
    /// code to scan in the app (Me → Personal node), then runs like `servir`.
    Appairer {
        #[arg(long, default_value_t = 30)]
        intervalle: u64,
        /// Stop once paired instead of serving (e.g. to start the system service next).
        #[arg(long)]
        sans_servir: bool,
    },
    /// Phone side, for tests from a terminal: pairs the personal node whose code is given.
    LierNoeud { code: String },
    /// Runs continuously: serves your posts and synchronises every 30 s.
    Servir {
        #[arg(long, default_value_t = 30)]
        intervalle: u64,
    },
    /// Runs a community mailbox for Tilo points (relay mode, no account): it keeps the public
    /// state of the points that list `url` and sealed envelopes about them, at most 7 days.
    /// Prints the announcement to serve at `<url>/.well-known/tilo-boite.json`.
    Boite {
        /// The https URL points list as their mailbox, e.g. https://boite.example.ch
        #[arg(long)]
        url: String,
        /// Proof of work required on deposits (leading zero bits).
        #[arg(long, default_value_t = noyau::limites::ENVELOPPE_TRAVAIL_BITS)]
        travail: u32,
    },
    /// Remembers the network address of a community mailbox (from its announcement).
    ConnaitreBoite { url: String, adresse: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let mode = if cli.local { Mode::Local } else { Mode::Internet };
    if let Commande::Appairer {
        intervalle,
        sans_servir,
    } = &cli.commande
    {
        if ouvrir_stockage(&cli.dossier)?.identite()?.is_some() {
            anyhow::bail!(
                "{} already holds an account: use `servir`, or another --dossier",
                cli.dossier.display()
            );
        }
        let compte = attendre_appairage(&cli.dossier, mode, cli.port, |code| {
            println!("In the Tilo app: Me → Personal node → Scan, and point at this code:\n");
            afficher_qr(code);
            println!("\nOr paste this code in the app:\n{code}");
            if let Ok(verification) = noeud::code_de_verification(code) {
                println!(
                    "\nVerification code: {verification}\nThe phone shows a code too: pair only if it is exactly this one."
                );
            }
            println!("\nWaiting for the phone…");
        })
        .await?;
        println!(
            "Paired with {}'s phone. This device is now their personal node.",
            compte.identite().nom
        );
        if *sans_servir {
            return Ok(());
        }
        return servir(compte, &cli.dossier, mode, cli.port, *intervalle).await;
    }
    if let Commande::Boite { url, travail } = &cli.commande {
        let boite = noeud::BoiteCommunautaire::demarrer(&cli.dossier, url, *travail, mode, cli.port).await?;
        boite.attendre_en_ligne(Duration::from_secs(10)).await;
        println!("Mailbox running. Serve this at {url}{}:\n", noyau::boite::CHEMIN_ANNONCE);
        println!("{}", boite.annonce()?.json());
        loop {
            tokio::time::sleep(Duration::from_secs(300)).await;
            let (points, enveloppes) = boite.etat()?;
            println!("{points} point(s) served, {enveloppes} envelope(s) waiting");
        }
    }
    let stockage = ouvrir_stockage(&cli.dossier)?;

    if let Commande::Creer { nom, lat, lon } = &cli.commande {
        let compte = Compte::creer(stockage, nom, *lat, *lon)?;
        println!(
            "Account created: {} (zone {}, key {})",
            compte.identite().nom,
            compte.identite().zone,
            compte.cle()
        );
        return Ok(());
    }
    let mut compte = Compte::ouvrir(stockage)?;

    match cli.commande {
        Commande::Creer { .. } | Commande::Boite { .. } => unreachable!(),
        Commande::ConnaitreBoite { url, adresse } => {
            compte.definir_boite(&url, Some(&adresse))?;
            println!("Mailbox {url} known.");
        }
        Commande::Ajouter { invitation } => {
            let contact = compte.ajouter_contact(&invitation)?;
            println!("Contact added: {} (zone {})", contact.nom, contact.zone);
        }
        Commande::Contacts => {
            for c in compte.contacts()? {
                println!("{}  zone {}  key {}", c.nom, c.zone, c.cle);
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
                points: vec![],
            };
            let post = compte.publier(&texte, octets.as_deref(), !non_relayable, audience)?;
            println!(
                "Published (no. {}, {} bytes) {}",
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
            println!("Edited: the new version will replace the old one for your contacts.");
        }
        Commande::Suspendre { id, reactiver } => {
            let post = trouver(&compte, &id)?;
            compte.suspendre(&post.id(), !reactiver)?;
            println!(
                "{}",
                if reactiver {
                    "Reactivated"
                } else {
                    "Suspended: invisible to others"
                }
            );
        }
        Commande::Pause { reactiver } => {
            compte.mettre_en_pause(!reactiver)?;
            println!(
                "{}",
                if reactiver {
                    "Profile reactivated"
                } else {
                    "Profile paused: nothing is visible any more"
                }
            );
        }
        Commande::Classer { nom, groupe: g, niveau } => {
            let contact = compte
                .contacts()?
                .into_iter()
                .find(|c| c.nom == nom)
                .ok_or_else(|| anyhow::anyhow!("no contact named {nom}"))?;
            compte.classer(&contact.cle, Some(groupe(&g)?), niveau)?;
            println!("{nom} filed under {g}, level {niveau}");
        }
        Commande::Relayer { id, commentaire } => {
            let post = trouver(&compte, &id)?;
            let relais = compte.relayer(&post, &commentaire)?;
            println!(
                "Relayed (relay {} of {})",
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
                    "In showcase: this post will not expire"
                } else {
                    "Removed from showcase"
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
        Commande::Rencontrer => {
            let noeud = Noeud::demarrer(compte, &cli.dossier, mode, cli.port).await?;
            noeud.attendre_en_ligne(Duration::from_secs(10)).await;
            let code = noeud.montrer_rencontre()?;
            afficher_qr(&code);
            println!("\nOr paste this code:\n{code}\n\nWaiting for someone to scan it (10 minutes)…");
            let debut = std::time::Instant::now();
            while debut.elapsed() < Duration::from_millis(noyau::limites::INVITATION_EPHEMERE_MS) {
                if let Some(e) = noeud.rencontres_entrantes().into_iter().next() {
                    afficher_apercu(&e.apercu, &e.sas);
                    let oui = demander_oui("Do both screens show these digits, and is this the person in front of you?")?;
                    noeud.decider_rencontre(&e.apercu.cle, oui)?;
                    if oui {
                        for _ in 0..600 {
                            if noeud.compte.lock().map_err(|_| anyhow::anyhow!("lock"))?.contact(&e.apercu.cle)?.is_some_and(|c| c.rencontre.is_some()) {
                                println!("You met {}: the meeting is signed by both.", e.apercu.nom);
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                    }
                    break;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            noeud.arreter().await?;
        }
        Commande::Scanner { code } => {
            let noeud = Noeud::demarrer(compte, &cli.dossier, mode, cli.port).await?;
            noeud.attendre_en_ligne(Duration::from_secs(10)).await;
            let s = noeud.scanner_rencontre(&code).await?;
            afficher_apercu(&s.apercu, &s.sas);
            if demander_oui("Do both screens show these digits, and is this the person in front of you?")? {
                if s.en_ligne {
                    noeud.confirmer_rencontre(&s.apercu.cle).await?;
                    println!("You met {}: the meeting is signed by both.", s.apercu.nom);
                } else {
                    let demi = noeud.code_rencontre_sans_reseau(&s.apercu.cle)?;
                    println!("No network: let {} scan this code.\n", s.apercu.nom);
                    afficher_qr(&demi);
                    println!("\n{demi}\n\nThe meeting completes at your next sync with them.");
                }
            }
            noeud.arreter().await?;
        }
        Commande::Synchroniser => {
            let noeud = Noeud::demarrer(compte, &cli.dossier, mode, cli.port).await?;
            noeud.attendre_en_ligne(Duration::from_secs(10)).await;
            let n = noeud.synchroniser().await?;
            println!("{n} new post(s)");
            noeud.arreter().await?;
        }
        Commande::Servir { intervalle } => {
            return servir(compte, &cli.dossier, mode, cli.port, intervalle).await;
        }
        Commande::Appairer { .. } => unreachable!(),
        Commande::LierNoeud { code } => {
            let noeud = Noeud::demarrer(compte, &cli.dossier, mode, cli.port).await?;
            noeud.attendre_en_ligne(Duration::from_secs(10)).await;
            noeud.appairer_noeud(&code).await?;
            println!("Personal node paired.");
            noeud.arreter().await?;
        }
    }
    Ok(())
}

/// "Who signed this and since when", before confirming a meeting.
fn afficher_apercu(a: &noyau::rencontre::Apercu, sas: &str) {
    println!("\n{} (zone {}), key fingerprint {}", a.nom, a.zone, a.empreinte);
    if a.deja_rencontre {
        println!("Already met: this confirms your meeting again.");
    } else if a.deja_contact {
        println!("Already a contact: this confirms your meeting.");
    }
    if !a.parrains_connus.is_empty() {
        println!("Sponsored by your contacts: {}", a.parrains_connus.join(", "));
    }
    if let Some(depuis) = a.connu_depuis {
        println!("Known since {} (Unix ms)", depuis);
    }
    if a.inconnu() {
        println!("New to you: nobody you know has met this account.");
    }
    println!("\n    Digits: {sas}\n");
}

fn demander_oui(question: &str) -> Result<bool> {
    println!("{question} [y/N]");
    let mut ligne = String::new();
    std::io::stdin().read_line(&mut ligne)?;
    Ok(matches!(ligne.trim(), "y" | "Y" | "yes" | "o" | "oui"))
}

/// Runs continuously: serves the posts and synchronises every `intervalle` seconds.

async fn servir(
    compte: Compte,
    dossier: &std::path::Path,
    mode: Mode,
    port: Option<u16>,
    intervalle: u64,
) -> Result<()> {
    let noeud = Noeud::demarrer(compte, dossier, mode, port).await?;
    noeud.attendre_en_ligne(Duration::from_secs(10)).await;
    println!(
        "{} online ({}). Press Ctrl+C to stop.",
        if noeud.est_noeud_perso { "Personal node" } else { "Node" },
        noeud.endpoint().id().fmt_short()
    );
    let mut minuteur = tokio::time::interval(Duration::from_secs(intervalle));
    loop {
        tokio::select! {
            _ = minuteur.tick() => {
                match noeud.synchroniser().await {
                    Ok(0) => {}
                    Ok(n) => println!("{n} new post(s)"),
                    Err(e) => eprintln!("sync: {e:#}"),
                }
            }
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    noeud.arreter().await
}

/// Draws a QR code in the terminal (two rows per character).
fn afficher_qr(texte: &str) {
    match qrcode::QrCode::with_error_correction_level(texte, qrcode::EcLevel::L) {
        Ok(code) => println!(
            "{}",
            code.render::<qrcode::render::unicode::Dense1x2>()
                .dark_color(qrcode::render::unicode::Dense1x2::Light)
                .light_color(qrcode::render::unicode::Dense1x2::Dark)
                .quiet_zone(true)
                .build()
        ),
        Err(e) => eprintln!("(QR code unavailable: {e})"),
    }
}

fn groupe(nom: &str) -> Result<Groupe> {
    Groupe::TOUS
        .iter()
        .copied()
        .find(|g| g.nom().eq_ignore_ascii_case(nom))
        .ok_or_else(|| anyhow::anyhow!("unknown group: {nom} (famille, pro, voisins, connaissances)"))
}

fn trouver(compte: &Compte, debut: &str) -> Result<Post> {
    let mut trouves = compte
        .fil_complet(usize::MAX)?
        .into_iter()
        .filter(|p| p.id().starts_with(debut));
    match (trouves.next(), trouves.next()) {
        (Some(p), None) => Ok(p),
        (None, _) => anyhow::bail!("no post starts with {debut}"),
        _ => anyhow::bail!("several posts start with {debut}: give more characters"),
    }
}

fn afficher(post: &Post) {
    let id = post.id();
    let chaine = post.chaine_relais();
    if !chaine.is_empty() {
        println!("  ↻ relayed by {}", chaine.join(" → "));
    }
    let post = post.racine();
    let c = &post.contenu;
    let media = c
        .media
        .as_ref()
        .map(|m| {
            format!(
                "  [{:?} {}x{}, {} KB]",
                m.type_media,
                m.largeur,
                m.hauteur,
                m.donnees.len() / 1024
            )
        })
        .unwrap_or_default();
    let relais = if c.relayable { "" } else { "  (not relayable)" };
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
