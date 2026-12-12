//! Network layer: peer-to-peer post synchronisation with Iroh (QUIC).
//!
//! Protocol `reseau-local/sync/0`, one question and one answer per stream:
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
use noyau::{
    CleAuteur, ClientPilote, Commande, Compte, DemandeLiaison, Droits, OrdreSigne, ReponsePilote, StockageSqlite,
};

pub const ALPN: &[u8] = b"reseau-local/sync/0";
/// Commands from a linked computer to the phone.
pub const ALPN_PILOTAGE: &[u8] = b"tilo/pilotage/0";
/// Link confirmation, from the phone to the computer.
pub const ALPN_LIAISON: &[u8] = b"tilo/liaison/0";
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
}

impl Noeud {
    /// Starts the node and begins serving posts to contacts.
    pub async fn demarrer(compte: Compte, dossier: &Path, mode: Mode, port: Option<u16>) -> Result<Self> {
        let secret = cle_reseau(dossier)?;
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
        let router = Router::builder(endpoint)
            .accept(ALPN, service)
            .accept(ALPN_PILOTAGE, pilotage)
            .spawn();
        Ok(Noeud { compte, router })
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

    /// Fetches missing posts from all reachable contacts.
    /// Returns the number of new posts.
    pub async fn synchroniser(&self) -> Result<usize> {
        let contacts = verrou(&self.compte)?.contacts()?;
        let mut total = 0;
        for contact in contacts {
            let Some(adresse) = &contact.adresse_reseau else {
                continue;
            };
            match tokio::time::timeout(Duration::from_secs(15), self.synchroniser_avec(contact.cle, adresse)).await {
                Ok(Ok(n)) => total += n,
                Ok(Err(e)) => eprintln!("  {} : {e:#}", contact.nom),
                Err(_) => eprintln!("  {} : timed out", contact.nom),
            }
        }
        Ok(total)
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
            eprintln!("  {} post(s) rejected", bilan.rejetes);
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
        let compte = verrou(&self.compte)?;
        Ok(compte.repondre(&demande, self.moi_reseau.as_bytes(), connexion.remote_id().as_bytes()))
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
}
