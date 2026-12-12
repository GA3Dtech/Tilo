//! Network layer: peer-to-peer post synchronisation with Iroh (QUIC).
//!
//! Protocol `tilo/sync/2`, one question and one answer per stream:
//! 1. The requester proves its identity: it signs the network identifiers of
//!    both devices with its account key.
//! 2. For each author it is interested in, it states the next sequence
//!    number it is missing.
//! 3. The server only answers its contacts, and only sends back its own
//!    posts (prototype). Each post is verified on receipt.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, SecretKey};

use noyau::pilotage::{AppareilLie, ConfirmationLiaison};
use noyau::synchro::{Demande, Reponse};
use noyau::{Bilan, Collecte, Identite, Instantane};
use noyau::{
    CleAuteur, ClientPilote, Commande, Compte, DemandeLiaison, Droits, OrdreSigne, ReponsePilote, StockageSqlite,
};
use serde::{Deserialize, Serialize};

mod boite;
mod rencontre;
pub use boite::{ALPN_BOITE, BoiteCommunautaire, VisiteBoite};
pub use rencontre::{ALPN_RENCONTRE, RencontreEntrante, RencontreSortante};

pub const ALPN: &[u8] = b"tilo/sync/2";
/// Commands from a linked computer to the phone.
pub const ALPN_PILOTAGE: &[u8] = b"tilo/pilotage/1";
/// Link confirmation, from the phone to the computer.
pub const ALPN_LIAISON: &[u8] = b"tilo/liaison/1";
/// Phone ↔ personal node (same owner): pairing, then snapshot / collection exchanges.
pub const ALPN_PERSO: &[u8] = b"tilo/noeud-perso/2";
/// Prefix of the pairing code shown by a personal node.
const PREFIXE_CODE_NOEUD: &str = "tilo-noeud1.";
/// On a personal node: the network identifiers of the paired phones, one per line.
const FICHIER_TELEPHONES: &str = "telephones";
/// Maximum message size: a post with its GIF fits comfortably.
const MESSAGE_MAX_OCTETS: usize = 1024 * 1024;
use noyau::synchro::POSTS_PAR_REPONSE;

pub type CompteParta = Arc<Mutex<Compte>>;

/// How the device connects to the rest of the network.
#[derive(Clone, Copy, Debug)]
pub enum Mode {
    /// n0 relay and directory: works across the Internet and NATs.
    Internet,
    /// Local network only, no relay: handy for tests.
    Local,
}

/// A node: the local account plus its network endpoint.
pub struct Noeud {
    pub compte: CompteParta,
    router: Router,
    /// This device is someone's personal node (it has paired phones).
    pub est_noeud_perso: bool,
    /// My posts the personal node already holds (phone side), to send only the new ones.
    deja_sur_le_noeud: Mutex<Vec<String>>,
    /// What happened during the last sync rounds, for testers (shown in the app).
    journal: Mutex<std::collections::VecDeque<EntreeJournal>>,
    /// Meetings in progress (proof of meeting handshake).
    rencontres: Arc<rencontre::EtatRencontres>,
}

/// One line of the sync journal. Text in English: it is a diagnostic tool, not interface text.
#[derive(Clone, Debug)]
pub struct EntreeJournal {
    pub horodatage: u64,
    pub ok: bool,
    pub texte: String,
}

/// Lines kept in the sync journal.
const JOURNAL_MAX: usize = 300;

impl Noeud {
    /// Starts the node and begins serving posts to contacts.
    pub async fn demarrer(compte: Compte, dossier: &Path, mode: Mode, port: Option<u16>) -> Result<Self> {
        let secret = cle_reseau(dossier)?;
        // A personal node keeps the port it was paired on, so that its address stays valid.
        let port = port.or_else(|| port_retenu(dossier));
        let mut constructeur = match mode {
            Mode::Internet => Endpoint::builder(presets::N0),
            Mode::Local => Endpoint::builder(presets::N0DisableRelay),
        }
        .secret_key(secret);
        if let Some(port) = port {
            constructeur = constructeur.bind_addr(format!("0.0.0.0:{port}"))?;
        }
        let endpoint = constructeur.bind().await?;
        let compte = Arc::new(Mutex::new(compte));
        let service = Service {
            compte: compte.clone(),
            moi_reseau: endpoint.id(),
        };
        let pilotage = ServicePilotage { compte: compte.clone() };
        let perso = ServicePerso {
            compte: compte.clone(),
            dossier: dossier.to_path_buf(),
        };
        let rencontres = Arc::new(rencontre::EtatRencontres::default());
        let service_rencontre = rencontre::ServiceRencontre {
            compte: compte.clone(),
            etat: rencontres.clone(),
        };
        let router = Router::builder(endpoint)
            .accept(ALPN, service)
            .accept(ALPN_PILOTAGE, pilotage)
            .accept(ALPN_PERSO, perso)
            .accept(ALPN_RENCONTRE, service_rencontre)
            .spawn();
        Ok(Noeud {
            compte,
            router,
            est_noeud_perso: !telephones_appaires(dossier).is_empty(),
            deja_sur_le_noeud: Mutex::new(Vec::new()),
            journal: Mutex::new(std::collections::VecDeque::new()),
            rencontres,
        })

    }

    /// The phone has scanned the code shown by a computer: it links it, then
    /// sends it its address so it can receive its commands.
    pub async fn accepter_liaison(&self, code: &str, droits: Droits, duree_ms: u64) -> Result<AppareilLie> {
        let demande = DemandeLiaison::decoder(code)?;
        let (lie, nom) = {
            let mut compte = verrou(&self.compte)?;
            (
                compte.lier_appareil(&demande, droits, duree_ms)?,
                compte.identite().nom.clone(),
            )
        };
        if let Some(adresse) = &demande.adresse_reseau {
            let adresse: EndpointAddr = decoder_adresse(adresse).context("computer address unreadable")?;
            let confirmation = ConfirmationLiaison {
                cle_session: demande.cle_session,
                nom_compte: nom,
                droits,
                adresse_telephone: self.adresse()?,
            };
            let connexion = self.endpoint().connect(adresse, ALPN_LIAISON).await?;
            let (mut envoi, mut reception) = connexion.open_bi().await?;
            ecrire(&mut envoi, &postcard::to_stdvec(&confirmation)?).await?;
            envoi.finish()?;
            let _ = lire(&mut reception).await;
            connexion.close(0u32.into(), b"lie");
        }
        Ok(lie)
    }

    pub fn endpoint(&self) -> &Endpoint {
        self.router.endpoint()
    }

    /// Waits until reachable (relay contacted), for at most `delai`.
    pub async fn attendre_en_ligne(&self, delai: Duration) {
        let _ = tokio::time::timeout(delai, self.endpoint().online()).await;
    }

    /// Network address to put in the invitation (QR code).
    pub fn adresse(&self) -> Result<String> {
        let mut adresse = self.endpoint().addr();
        // Local addresses usable on the local network (useful without a relay).
        for socket in self.endpoint().bound_sockets() {
            if !socket.ip().is_unspecified() {
                adresse = adresse.with_ip_addr(socket);
            }
        }
        encoder_adresse(&adresse)
    }

    pub fn invitation(&self) -> Result<String> {
        let adresse = self.adresse()?;
        Ok(verrou(&self.compte)?.invitation(Some(adresse))?)
    }

    /// Adds a line to the sync journal (and to the terminal's error output on failure).
    pub fn noter(&self, ok: bool, texte: impl Into<String>) {
        let texte = texte.into();
        if !ok {
            eprintln!("  {texte}");
        }
        if let Ok(mut journal) = self.journal.lock() {
            journal.push_back(EntreeJournal {
                horodatage: noyau::maintenant_ms(),
                ok,
                texte,
            });
            while journal.len() > JOURNAL_MAX {
                journal.pop_front();
            }
        }
    }

    /// The sync journal, oldest first.
    pub fn journal(&self) -> Vec<EntreeJournal> {
        self.journal
            .lock()
            .map(|j| j.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// One sync round: exchange with my personal node (if I have one), then fetch
    /// missing posts from all reachable contacts, on each of their devices.
    /// Returns the number of new posts.
    pub async fn synchroniser(&self) -> Result<usize> {
        let mut total = 0;
        if !self.est_noeud_perso {
            self.annoncer_mes_appareils()?;
            if self.noeud_perso()?.is_some() {
                match tokio::time::timeout(Duration::from_secs(20), self.echanger_avec_noeud()).await {
                    Ok(Ok(bilan)) => {
                        total += bilan.nouveaux;
                        self.noter(
                            true,
                            format!(
                                "personal node: exchange ok, {} new post(s), {} message(s)",
                                bilan.nouveaux, bilan.messages
                            ),
                        );
                    }
                    Ok(Err(e)) => self.noter(false, format!("personal node: {e:#}")),
                    Err(_) => self.noter(false, "personal node: timed out"),
                }
            }
        }
        let contacts = verrou(&self.compte)?.contacts()?;
        for contact in contacts {
            let adresses = verrou(&self.compte)?.adresses_de(&contact.cle)?;
            // All the contact's devices at once (phone, personal node): whichever is awake answers.
            let essais = adresses.iter().map(|adresse| async move {
                tokio::time::timeout(Duration::from_secs(15), self.synchroniser_avec(contact.cle, adresse)).await
            });
            let resultats = futures_util::future::join_all(essais).await;
            for (adresse, r) in adresses.iter().zip(&resultats) {
                let appareil = decoder_adresse(adresse)
                    .map(|a| a.id.fmt_short().to_string())
                    .unwrap_or_else(|_| "?".into());
                match r {
                    Ok(Ok(n)) => {
                        total += n;
                        self.noter(true, format!("{} via {appareil}: {n} new post(s)", contact.nom));
                    }
                    Ok(Err(e)) => self.noter(false, format!("{} via {appareil}: {e:#}", contact.nom)),
                    Err(_) => self.noter(false, format!("{} via {appareil}: timed out", contact.nom)),
                }
            }
            if adresses.is_empty() {
                self.noter(false, format!("{}: no network address", contact.nom));
            }
        }
        // Community mailboxes of my points and of my passage contacts' points.
        if let Err(e) = self.echanger_avec_boites().await {
            self.noter(false, format!("mailboxes: {e:#}"));
        }
        Ok(total)
    }

    // --- Personal node, phone side ---

    /// Address of my personal node, if I have paired one.
    pub fn noeud_perso(&self) -> Result<Option<String>> {
        Ok(verrou(&self.compte)?.noeud_perso()?)
    }

    /// Tells my contacts (through the signed device list) where to reach me:
    /// this phone, then my personal node.
    fn annoncer_mes_appareils(&self) -> Result<()> {
        let Some(noeud) = self.noeud_perso()? else {
            return Ok(());
        };
        let moi = self.adresse()?;
        verrou(&self.compte)?.definir_mes_appareils(&[moi, noeud])?;
        Ok(())
    }

    /// The phone has scanned the code shown by its personal node: it hands over its
    /// identity and a full snapshot, over a connection authenticated by the code.
    pub async fn appairer_noeud(&self, code: &str) -> Result<()> {
        let code = CodeNoeud::decoder(code)?;
        let adresse = decoder_adresse(&code.adresse)?;
        if adresse.id == self.endpoint().id() {
            bail!("this is this device's own code");
        }
        let message = {
            let compte = verrou(&self.compte)?;
            let identite = compte.identite();
            MessagePerso::Appairage {
                secret_code: code.secret,
                cle: identite.secret(),
                nom: identite.nom.clone(),
                zone: identite.zone.clone(),
                instantane: compte.instantane()?,
            }
        };
        match self.envoyer_au_noeud(adresse, &message).await? {
            ReponsePerso::Appaire => {}
            ReponsePerso::Refus(raison) => bail!("the node refused: {raison}"),
            ReponsePerso::Collecte { .. } => bail!("unexpected answer"),
        }
        verrou(&self.compte)?.definir_noeud_perso(Some(&code.adresse))?;
        self.annoncer_mes_appareils()?;
        Ok(())
    }

    /// Forgets my personal node (it keeps its copy until it is reset).
    pub fn oublier_noeud(&self) -> Result<()> {
        let mut compte = verrou(&self.compte)?;
        compte.definir_noeud_perso(None)?;
        let moi = self.adresse()?;
        compte.definir_mes_appareils(&[moi])?;
        Ok(())
    }

    /// Sends my snapshot to my node and integrates what it collected from my contacts.
    pub async fn echanger_avec_noeud(&self) -> Result<Bilan> {
        let adresse = self.noeud_perso()?.ok_or_else(|| anyhow!("no personal node"))?;
        let adresse = decoder_adresse(&adresse)?;
        let message = {
            let compte = verrou(&self.compte)?;
            let deja = self.deja_sur_le_noeud.lock().map_err(|_| anyhow!("lock"))?.clone();
            MessagePerso::Echange {
                connus: compte.fil_complet(usize::MAX)?.iter().map(|p| p.id()).collect(),
                instantane: compte.instantane_sans(&deja)?,
            }
        };
        match self.envoyer_au_noeud(adresse, &message).await? {
            ReponsePerso::Collecte { collecte, mes_posts } => {
                *self.deja_sur_le_noeud.lock().map_err(|_| anyhow!("lock"))? = mes_posts;
                let mut compte = verrou(&self.compte)?;
                let bilan = compte.integrer_collecte(collecte)?;
                compte.purger()?;
                Ok(bilan)
            }
            ReponsePerso::Refus(raison) => bail!("the node refused: {raison}"),
            ReponsePerso::Appaire => bail!("unexpected answer"),
        }
    }

    async fn envoyer_au_noeud(&self, adresse: EndpointAddr, message: &MessagePerso) -> Result<ReponsePerso> {
        let connexion = self.endpoint().connect(adresse, ALPN_PERSO).await?;
        let (mut envoi, mut reception) = connexion.open_bi().await?;
        ecrire(&mut envoi, &postcard::to_stdvec(message)?).await?;
        envoi.finish()?;
        let reponse: ReponsePerso = postcard::from_bytes(&lire(&mut reception).await?)?;
        connexion.close(0u32.into(), b"merci");
        Ok(reponse)
    }

    async fn synchroniser_avec(&self, auteur: CleAuteur, adresse: &str) -> Result<usize> {
        let adresse: EndpointAddr = decoder_adresse(adresse).context("network address unreadable")?;
        let serveur = adresse.id;
        let demande = verrou(&self.compte)?.demande(auteur, serveur.as_bytes(), self.endpoint().id().as_bytes())?;
        let connexion = self.endpoint().connect(adresse, ALPN).await?;
        let (mut envoi, mut reception) = connexion.open_bi().await?;
        ecrire(&mut envoi, &postcard::to_stdvec(&demande)?).await?;
        envoi.finish()?;
        let reponse: Reponse = postcard::from_bytes(&lire(&mut reception).await?)?;
        connexion.close(0u32.into(), b"merci");
        let mut compte = verrou(&self.compte)?;
        let bilan = compte.integrer(auteur, reponse)?;
        if bilan.rejetes > 0 {
            self.noter(
                false,
                format!(
                    "{} post(s) rejected (invalid, removed by a jury, or author blocked), of which {} for the author's tier or quota",
                    bilan.rejetes, bilan.rejetes_palier
                ),
            );
        }
        if bilan.decisions > 0 {
            self.noter(true, format!("{} jury decision(s) received", bilan.decisions));
        }
        compte.purger()?;
        Ok(bilan.nouveaux)
    }

    pub async fn arreter(self) -> Result<()> {
        self.router.shutdown().await.map_err(|e| anyhow!("{e}"))?;
        Ok(())
    }
}

/// Answers contacts' synchronisation requests.
#[derive(Clone)]
struct Service {
    compte: CompteParta,
    /// Network identifier of this device, included in the identity proof.
    moi_reseau: iroh::EndpointId,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Service({})", self.moi_reseau.fmt_short())
    }
}

impl ProtocolHandler for Service {
    async fn accept(&self, connexion: Connection) -> Result<(), AcceptError> {
        let (mut envoi, mut reception) = connexion.accept_bi().await?;
        let reponse = match self.traiter(&connexion, &mut reception).await {
            Ok(reponse) => reponse,
            Err(e) => Reponse::Refus(e.to_string()),
        };
        let octets = postcard::to_stdvec(&reponse).map_err(AcceptError::from_err)?;
        ecrire(&mut envoi, &octets)
            .await
            .map_err(|e| AcceptError::from_boxed(e.into()))?;
        envoi.finish()?;
        connexion.closed().await;
        Ok(())
    }
}

impl Service {
    /// All the rules (proof, contacts, restricted) live in `noyau::synchro`.
    async fn traiter(&self, connexion: &Connection, reception: &mut RecvStream) -> Result<Reponse> {
        let demande: Demande = postcard::from_bytes(&lire(reception).await?)?;
        let mut compte = verrou(&self.compte)?;
        // Also takes the sealed envelopes the requester hands over (passage contacts, two hops).
        Ok(compte.servir(&demande, self.moi_reseau.as_bytes(), connexion.remote_id().as_bytes()))
    }
}

/// Executes the commands of linked computers. All the rules live in `noyau::pilotage`.
#[derive(Clone)]
struct ServicePilotage {
    compte: CompteParta,
}

impl std::fmt::Debug for ServicePilotage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServicePilotage")
    }
}

impl ProtocolHandler for ServicePilotage {
    async fn accept(&self, connexion: Connection) -> Result<(), AcceptError> {
        // A connection can carry several commands, one stream per command.
        while let Ok((mut envoi, mut reception)) = connexion.accept_bi().await {
            let reponse = match lire(&mut reception).await {
                Ok(octets) => match postcard::from_bytes::<OrdreSigne>(&octets) {
                    Ok(ordre) => match self.compte.lock() {
                        Ok(mut compte) => compte.executer(&ordre),
                        Err(_) => ReponsePilote::Refus("account lock".into()),
                    },
                    Err(_) => ReponsePilote::Refus("command unreadable".into()),
                },
                Err(e) => ReponsePilote::Refus(e.to_string()),
            };
            let octets = postcard::to_stdvec(&reponse).map_err(AcceptError::from_err)?;
            ecrire(&mut envoi, &octets)
                .await
                .map_err(|e| AcceptError::from_boxed(e.into()))?;
            envoi.finish()?;
        }
        Ok(())
    }
}

/// The linked computer: an in-memory session key and a network endpoint.
/// This is what the web version will run in the browser (Iroh compiled to
/// WebAssembly, connections through a relay); here, native, for tests and the terminal.
pub struct Ordinateur {
    router: Router,
    client: Mutex<ClientPilote>,
    confirmation: Arc<Mutex<Option<ConfirmationLiaison>>>,
}

#[derive(Clone)]
struct ServiceLiaison {
    cle_session: CleAuteur,
    confirmation: Arc<Mutex<Option<ConfirmationLiaison>>>,
}

impl std::fmt::Debug for ServiceLiaison {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServiceLiaison")
    }
}

impl ProtocolHandler for ServiceLiaison {
    async fn accept(&self, connexion: Connection) -> Result<(), AcceptError> {
        let (mut envoi, mut reception) = connexion.accept_bi().await?;
        let octets = lire(&mut reception)
            .await
            .map_err(|e| AcceptError::from_boxed(e.into()))?;
        let confirmation: ConfirmationLiaison = postcard::from_bytes(&octets).map_err(AcceptError::from_err)?;
        let accepte = confirmation.cle_session == self.cle_session;
        if accepte && let Ok(mut c) = self.confirmation.lock() {
            *c = Some(confirmation);
        }
        ecrire(&mut envoi, if accepte { b"ok" } else { b"non" })
            .await
            .map_err(|e| AcceptError::from_boxed(e.into()))?;
        envoi.finish()?;
        connexion.closed().await;
        Ok(())
    }
}

impl Ordinateur {
    pub async fn demarrer(nom_appareil: &str, mode: Mode) -> Result<Self> {
        let endpoint = match mode {
            Mode::Internet => Endpoint::builder(presets::N0),
            Mode::Local => Endpoint::builder(presets::N0DisableRelay),
        }
        .bind()
        .await?;
        let client = ClientPilote::nouveau(nom_appareil);
        let confirmation = Arc::new(Mutex::new(None));
        let service = ServiceLiaison {
            cle_session: client.cle(),
            confirmation: confirmation.clone(),
        };
        let router = Router::builder(endpoint).accept(ALPN_LIAISON, service).spawn();
        Ok(Ordinateur {
            router,
            client: Mutex::new(client),
            confirmation,
        })
    }

    /// The code to display as a QR code, to be scanned with the phone.
    pub fn code_liaison(&self) -> Result<String> {
        let mut adresse = self.router.endpoint().addr();
        for socket in self.router.endpoint().bound_sockets() {
            if !socket.ip().is_unspecified() {
                adresse = adresse.with_ip_addr(socket);
            }
        }
        let client = self.client.lock().map_err(|_| anyhow!("lock"))?;
        Ok(client.demande_liaison_a(Some(encoder_adresse(&adresse)?)).encoder()?)
    }

    pub fn empreinte(&self) -> Result<String> {
        Ok(self
            .client
            .lock()
            .map_err(|_| anyhow!("lock"))?
            .demande_liaison()
            .empreinte())
    }

    /// Linked to a phone? (account name and rights)
    pub fn liaison(&self) -> Option<ConfirmationLiaison> {
        self.confirmation.lock().ok()?.clone()
    }

    /// Sends a command to the linked phone and returns its reply.
    pub async fn envoyer(&self, commande: Commande) -> Result<ReponsePilote> {
        let telephone = self.liaison().ok_or_else(|| anyhow!("not linked to a phone yet"))?;
        let adresse = decoder_adresse(&telephone.adresse_telephone)?;
        let ordre = self.client.lock().map_err(|_| anyhow!("lock"))?.ordre(commande)?;
        let connexion = self.router.endpoint().connect(adresse, ALPN_PILOTAGE).await?;
        let (mut envoi, mut reception) = connexion.open_bi().await?;
        ecrire(&mut envoi, &postcard::to_stdvec(&ordre)?).await?;
        envoi.finish()?;
        let reponse: ReponsePilote = postcard::from_bytes(&lire(&mut reception).await?)?;
        connexion.close(0u32.into(), b"merci");
        Ok(reponse)
    }

    pub async fn arreter(self) -> Result<()> {
        self.router.shutdown().await.map_err(|e| anyhow!("{e}"))?;
        Ok(())
    }
}

// --- Personal node ---

/// What the personal node shows (QR code, text) so that the phone can pair with it.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct CodeNoeud {
    adresse: String,
    /// One-time secret: proves that the phone really scanned this screen.
    secret: [u8; 32],
}

/// Verification code shown both by the node (terminal) and by the phone before pairing.
/// The phone hands over the account key only after the person confirmed the two match:
/// a fake QR code (a sticker, a screenshot from someone else) leads to another node, whose
/// code differs from the one on the person's own terminal.
pub fn code_de_verification(code: &str) -> Result<String> {
    let c = CodeNoeud::decoder(code)?;
    let adresse = decoder_adresse(&c.adresse)?;
    let mut h = blake3::Hasher::new();
    h.update(b"tilo/sas-noeud/1");
    h.update(adresse.id.as_bytes());
    h.update(&c.secret);
    let n = u32::from_le_bytes(h.finalize().as_bytes()[..4].try_into()?) % 1_000_000;
    Ok(format!("{:03} {:03}", n / 1000, n % 1000))
}

impl CodeNoeud {
    fn encoder(&self) -> Result<String> {
        Ok(format!(
            "{PREFIXE_CODE_NOEUD}{}",
            data_encoding::BASE64URL_NOPAD.encode(&postcard::to_stdvec(self)?)
        ))
    }

    fn decoder(texte: &str) -> Result<Self> {
        let corps = texte
            .trim()
            .strip_prefix(PREFIXE_CODE_NOEUD)
            .ok_or_else(|| anyhow!("this is not a personal node code"))?;
        Ok(postcard::from_bytes(
            &data_encoding::BASE64URL_NOPAD.decode(corps.as_bytes())?,
        )?)
    }
}

#[derive(Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
enum MessagePerso {
    /// First contact: my identity (secret key included) and everything I have.
    Appairage {
        secret_code: [u8; 32],
        cle: [u8; 32],
        nom: String,
        zone: String,
        instantane: Instantane,
    },
    /// Regular exchange: my latest state, and the posts I already have.
    Echange {
        connus: Vec<String>,
        instantane: Instantane,
    },
}

#[derive(Serialize, Deserialize)]
enum ReponsePerso {
    Appaire,
    /// What the node fetched from my contacts, and the identifiers of my posts it holds.
    Collecte {
        collecte: Collecte,
        mes_posts: Vec<String>,
    },
    Refus(String),
}

/// On a personal node: the UDP port it was paired on.
const FICHIER_PORT: &str = "port";

fn port_retenu(dossier: &Path) -> Option<u16> {
    std::fs::read_to_string(dossier.join(FICHIER_PORT))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn telephones_appaires(dossier: &Path) -> Vec<iroh::EndpointId> {
    std::fs::read_to_string(dossier.join(FICHIER_TELEPHONES))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

fn ajouter_telephone(dossier: &Path, id: iroh::EndpointId) -> Result<()> {
    let mut ids = telephones_appaires(dossier);
    if !ids.contains(&id) {
        ids.push(id);
    }
    let texte: String = ids.iter().map(|i| format!("{i}\n")).collect();
    std::fs::write(dossier.join(FICHIER_TELEPHONES), texte)?;
    Ok(())
}

/// Serves the regular exchanges with the paired phones.
#[derive(Clone)]
struct ServicePerso {
    compte: CompteParta,
    dossier: PathBuf,
}

impl std::fmt::Debug for ServicePerso {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServicePerso")
    }
}

impl ProtocolHandler for ServicePerso {
    async fn accept(&self, connexion: Connection) -> Result<(), AcceptError> {
        let (mut envoi, mut reception) = connexion.accept_bi().await?;
        let reponse = match self.traiter(&connexion, &mut reception).await {
            Ok(r) => r,
            Err(e) => ReponsePerso::Refus(e.to_string()),
        };
        let octets = postcard::to_stdvec(&reponse).map_err(AcceptError::from_err)?;
        ecrire(&mut envoi, &octets)
            .await
            .map_err(|e| AcceptError::from_boxed(e.into()))?;
        envoi.finish()?;
        connexion.closed().await;
        Ok(())
    }
}

impl ServicePerso {
    async fn traiter(&self, connexion: &Connection, reception: &mut RecvStream) -> Result<ReponsePerso> {
        if !telephones_appaires(&self.dossier).contains(&connexion.remote_id()) {
            bail!("this device is not paired with this node");
        }
        let MessagePerso::Echange { connus, instantane } = postcard::from_bytes(&lire(reception).await?)? else {
            bail!("already paired");
        };
        let mut compte = verrou(&self.compte)?;
        // Collect first, then apply: the snapshot never erases what was just collected.
        let collecte = compte.collecte(&connus)?;
        compte.appliquer_instantane(instantane)?;
        let mes_posts = compte.mes_posts()?.iter().map(|p| p.id()).collect();
        Ok(ReponsePerso::Collecte { collecte, mes_posts })
    }
}

/// Waits for a phone to pair with this device, which becomes its personal node.
/// `afficher` receives the code to show (QR code / text). Returns the account received.
pub async fn attendre_appairage(
    dossier: &Path,
    mode: Mode,
    port: Option<u16>,
    afficher: impl FnOnce(&str),
) -> Result<Compte> {
    let mut constructeur = match mode {
        Mode::Internet => Endpoint::builder(presets::N0),
        Mode::Local => Endpoint::builder(presets::N0DisableRelay),
    }
    .secret_key(cle_reseau(dossier)?)
    .alpns(vec![ALPN_PERSO.to_vec()]);
    if let Some(port) = port {
        constructeur = constructeur.bind_addr(format!("0.0.0.0:{port}"))?;
    }
    let endpoint = constructeur.bind().await?;
    if port.is_none()
        && let Some(socket) = endpoint.bound_sockets().into_iter().find(|s| s.is_ipv4())
    {
        std::fs::write(dossier.join(FICHIER_PORT), socket.port().to_string())?;
    }
    if matches!(mode, Mode::Internet) {
        let _ = tokio::time::timeout(Duration::from_secs(10), endpoint.online()).await;
    }
    let mut adresse = endpoint.addr();
    for socket in endpoint.bound_sockets() {
        if !socket.ip().is_unspecified() {
            adresse = adresse.with_ip_addr(socket);
        }
    }
    let secret = SecretKey::generate().to_bytes();
    afficher(
        &CodeNoeud {
            adresse: encoder_adresse(&adresse)?,
            secret,
        }
        .encoder()?,
    );
    loop {
        let Some(entrante) = endpoint.accept().await else {
            bail!("endpoint closed");
        };
        let Ok(connexion) = entrante.await else { continue };
        if connexion.alpn() != ALPN_PERSO {
            continue;
        }
        let Ok((mut envoi, mut reception)) = connexion.accept_bi().await else {
            continue;
        };
        let resultat: Result<Compte> = async {
            let MessagePerso::Appairage {
                secret_code,
                cle,
                nom,
                zone,
                instantane,
            } = postcard::from_bytes(&lire(&mut reception).await?)?
            else {
                bail!("pairing expected");
            };
            if secret_code != secret {
                bail!("wrong code");
            }
            let mut compte =
                Compte::avec_identite(ouvrir_stockage(dossier)?, Identite::depuis_octets(&cle, nom, zone))?;
            compte.appliquer_instantane(instantane)?;
            ajouter_telephone(dossier, connexion.remote_id())?;
            Ok(compte)
        }
        .await;
        let reponse = match &resultat {
            Ok(_) => ReponsePerso::Appaire,
            Err(e) => ReponsePerso::Refus(e.to_string()),
        };
        ecrire(&mut envoi, &postcard::to_stdvec(&reponse)?).await?;
        envoi.finish()?;
        let _ = tokio::time::timeout(Duration::from_secs(2), connexion.closed()).await;
        if let Ok(compte) = resultat {
            endpoint.close().await;
            return Ok(compte);
        }
    }
}

fn verrou(compte: &CompteParta) -> Result<std::sync::MutexGuard<'_, Compte>> {
    compte.lock().map_err(|_| anyhow!("account lock poisoned"))
}

/// Messages prefixed by their length (4 bytes, big-endian).
async fn ecrire(envoi: &mut SendStream, octets: &[u8]) -> Result<()> {
    if octets.len() > MESSAGE_MAX_OCTETS * POSTS_PAR_REPONSE {
        bail!("message too large");
    }
    envoi.write_all(&(octets.len() as u32).to_be_bytes()).await?;
    envoi.write_all(octets).await?;
    Ok(())
}

async fn lire(reception: &mut RecvStream) -> Result<Vec<u8>> {
    let mut entete = [0u8; 4];
    reception.read_exact(&mut entete).await?;
    let longueur = u32::from_be_bytes(entete) as usize;
    if longueur > MESSAGE_MAX_OCTETS * POSTS_PAR_REPONSE {
        bail!("message too large: {longueur} bytes");
    }
    let mut octets = vec![0u8; longueur];
    reception.read_exact(&mut octets).await?;
    Ok(octets)
}

/// Prefix of the compact network address (postcard + base64url): about a third shorter
/// than JSON, which keeps the invitation QR code easy to scan.
const PREFIXE_ADRESSE: &str = "a1.";

/// Encodes an Iroh address for an invitation or a link code.
pub fn encoder_adresse(adresse: &EndpointAddr) -> Result<String> {
    Ok(format!(
        "{PREFIXE_ADRESSE}{}",
        data_encoding::BASE64URL_NOPAD.encode(&postcard::to_stdvec(adresse)?)
    ))
}

/// Decodes an address: compact form, or the JSON of earlier versions.
pub fn decoder_adresse(texte: &str) -> Result<EndpointAddr> {
    match texte.strip_prefix(PREFIXE_ADRESSE) {
        Some(corps) => Ok(postcard::from_bytes(
            &data_encoding::BASE64URL_NOPAD.decode(corps.as_bytes())?,
        )?),
        None => Ok(serde_json::from_str(texte)?),
    }
}

/// The device's network key, distinct from the account key, created on first launch.
fn cle_reseau(dossier: &Path) -> Result<SecretKey> {
    let chemin: PathBuf = dossier.join("cle_reseau");
    if let Ok(octets) = std::fs::read(&chemin) {
        let octets: [u8; 32] = octets.try_into().map_err(|_| anyhow!("network key corrupted"))?;
        return Ok(SecretKey::from_bytes(&octets));
    }
    let cle = SecretKey::generate();
    std::fs::write(&chemin, cle.to_bytes())?;
    Ok(cle)
}

/// Opens (or creates) the local database in the node's folder.
pub fn ouvrir_stockage(dossier: &Path) -> Result<Box<StockageSqlite>> {
    std::fs::create_dir_all(dossier)?;
    Ok(Box::new(StockageSqlite::ouvrir(
        dossier
            .join("donnees.sqlite")
            .to_str()
            .ok_or_else(|| anyhow!("invalid path"))?,
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_compacte_aller_retour() {
        let id = SecretKey::generate().public();
        let adresse = EndpointAddr::new(id)
            .with_relay_url("https://euc1-1.relay.n0.iroh.link./".parse().unwrap())
            .with_ip_addr("10.0.0.48:44046".parse().unwrap());
        let compacte = encoder_adresse(&adresse).unwrap();
        let json = serde_json::to_string(&adresse).unwrap();
        assert!(compacte.len() < json.len(), "{} vs {}", compacte.len(), json.len());
        assert_eq!(decoder_adresse(&compacte).unwrap(), adresse);
        // Invitations from earlier versions (JSON) are still read.
        assert_eq!(decoder_adresse(&json).unwrap(), adresse);
    }

    #[test]
    fn code_de_verification_propre_a_chaque_noeud() {
        let code = |secret: [u8; 32]| {
            let adresse = EndpointAddr::new(SecretKey::generate().public());
            CodeNoeud { adresse: encoder_adresse(&adresse).unwrap(), secret }.encoder().unwrap()
        };
        let (vrai, faux) = (code([1; 32]), code([1; 32]));
        let v = code_de_verification(&vrai).unwrap();
        assert_eq!(v, code_de_verification(&vrai).unwrap(), "stable");
        assert_eq!(v.len(), 7, "{v}");
        assert_ne!(v, code_de_verification(&faux).unwrap(), "another node, another code");
    }
}
