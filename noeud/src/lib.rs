//! Couche réseau : synchronisation pair à pair des posts avec Iroh (QUIC).
//!
//! Protocole `reseau-local/sync/0`, une question et une réponse par flux :
//! 1. Le demandeur prouve son identité : il signe l'identifiant réseau des
//!    deux appareils avec sa clé de compte.
//! 2. Il indique, pour chaque auteur qui l'intéresse, le prochain numéro
//!    de séquence qui lui manque.
//! 3. Le serveur ne répond qu'à ses contacts, et ne renvoie que ses propres
//!    posts (prototype). Chaque post est vérifié à la réception.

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
/// Ordres d'un ordinateur lié vers le téléphone.
pub const ALPN_PILOTAGE: &[u8] = b"tilleul/pilotage/0";
/// Confirmation de liaison, du téléphone vers l'ordinateur.
pub const ALPN_LIAISON: &[u8] = b"tilleul/liaison/0";
/// Taille maximale d'un message : un post avec son GIF tient largement dedans.
const MESSAGE_MAX_OCTETS: usize = 1024 * 1024;
use noyau::synchro::POSTS_PAR_REPONSE;

pub type CompteParta = Arc<Mutex<Compte>>;

/// Comment l'appareil se connecte au reste du réseau.
#[derive(Clone, Copy, Debug)]
pub enum Mode {
    /// Relais et annuaire n0 : fonctionne à travers Internet et les NAT.
    Internet,
    /// Réseau local seulement, sans relais : pratique pour les tests.
    Local,
}

/// Un nœud : le compte local plus son point d'accès réseau.
pub struct Noeud {
    pub compte: CompteParta,
    router: Router,
}

impl Noeud {
    /// Démarre le nœud et commence à servir les posts aux contacts.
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

    /// Le téléphone a scanné le code affiché par un ordinateur : il le lie, puis lui
    /// envoie son adresse pour recevoir ses ordres.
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
            let adresse: EndpointAddr = serde_json::from_str(adresse).context("adresse de l'ordinateur illisible")?;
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

    /// Attend d'être joignable (relais contacté), au plus `delai`.
    pub async fn attendre_en_ligne(&self, delai: Duration) {
        let _ = tokio::time::timeout(delai, self.endpoint().online()).await;
    }

    /// Adresse réseau à mettre dans l'invitation (QR code).
    pub fn adresse(&self) -> Result<String> {
        let mut adresse = self.endpoint().addr();
        // Adresses locales utilisables pour le réseau local (utile hors relais).
        for socket in self.endpoint().bound_sockets() {
            if !socket.ip().is_unspecified() {
                adresse = adresse.with_ip_addr(socket);
            }
        }
        Ok(serde_json::to_string(&adresse)?)
    }

    pub fn invitation(&self) -> Result<String> {
        let adresse = self.adresse()?;
        Ok(verrou(&self.compte)?.invitation(Some(adresse))?)
    }

    /// Récupère les posts manquants chez tous les contacts joignables.
    /// Renvoie le nombre de nouveaux posts.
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
                Err(_) => eprintln!("  {} : délai dépassé", contact.nom),
            }
        }
        Ok(total)
    }

    async fn synchroniser_avec(&self, auteur: CleAuteur, adresse: &str) -> Result<usize> {
        let adresse: EndpointAddr = serde_json::from_str(adresse).context("adresse réseau illisible")?;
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
            eprintln!("  {} post(s) rejeté(s)", bilan.rejetes);
        }
        compte.purger()?;
        Ok(bilan.nouveaux)
    }

    pub async fn arreter(self) -> Result<()> {
        self.router.shutdown().await.map_err(|e| anyhow!("{e}"))?;
        Ok(())
    }
}

/// Répond aux demandes de synchronisation des contacts.
#[derive(Clone)]
struct Service {
    compte: CompteParta,
    /// Identifiant réseau de cet appareil, inclus dans la preuve d'identité.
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
    /// Toutes les règles (preuve, contacts, restreints) sont dans `noyau::synchro`.
    async fn traiter(&self, connexion: &Connection, reception: &mut RecvStream) -> Result<Reponse> {
        let demande: Demande = postcard::from_bytes(&lire(reception).await?)?;
        let compte = verrou(&self.compte)?;
        Ok(compte.repondre(&demande, self.moi_reseau.as_bytes(), connexion.remote_id().as_bytes()))
    }
}

/// Exécute les ordres des ordinateurs liés. Toutes les règles sont dans `noyau::pilotage`.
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
        // Une connexion peut porter plusieurs ordres, un flux par ordre.
        while let Ok((mut envoi, mut reception)) = connexion.accept_bi().await {
            let reponse = match lire(&mut reception).await {
                Ok(octets) => match postcard::from_bytes::<OrdreSigne>(&octets) {
                    Ok(ordre) => match self.compte.lock() {
                        Ok(mut compte) => compte.executer(&ordre),
                        Err(_) => ReponsePilote::Refus("verrou du compte".into()),
                    },
                    Err(_) => ReponsePilote::Refus("ordre illisible".into()),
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

/// L'ordinateur lié : une clé de session en mémoire et un point d'accès réseau.
/// C'est ce que la version web fera tourner dans le navigateur (Iroh compilé en
/// WebAssembly, connexions par relais) ; ici, en natif, pour les tests et le terminal.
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

    /// Le code à afficher en QR code, à scanner avec le téléphone.
    pub fn code_liaison(&self) -> Result<String> {
        let mut adresse = self.router.endpoint().addr();
        for socket in self.router.endpoint().bound_sockets() {
            if !socket.ip().is_unspecified() {
                adresse = adresse.with_ip_addr(socket);
            }
        }
        let client = self.client.lock().map_err(|_| anyhow!("verrou"))?;
        Ok(client
            .demande_liaison_a(Some(serde_json::to_string(&adresse)?))
            .encoder()?)
    }

    pub fn empreinte(&self) -> Result<String> {
        Ok(self
            .client
            .lock()
            .map_err(|_| anyhow!("verrou"))?
            .demande_liaison()
            .empreinte())
    }

    /// Lié à un téléphone ? (nom du compte et droits)
    pub fn liaison(&self) -> Option<ConfirmationLiaison> {
        self.confirmation.lock().ok()?.clone()
    }

    /// Envoie un ordre au téléphone lié et renvoie sa réponse.
    pub async fn envoyer(&self, commande: Commande) -> Result<ReponsePilote> {
        let telephone = self.liaison().ok_or_else(|| anyhow!("pas encore lié à un téléphone"))?;
        let adresse: EndpointAddr = serde_json::from_str(&telephone.adresse_telephone)?;
        let ordre = self.client.lock().map_err(|_| anyhow!("verrou"))?.ordre(commande)?;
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
    compte.lock().map_err(|_| anyhow!("verrou du compte empoisonné"))
}

/// Messages préfixés par leur longueur (4 octets, gros-boutiste).
async fn ecrire(envoi: &mut SendStream, octets: &[u8]) -> Result<()> {
    if octets.len() > MESSAGE_MAX_OCTETS * POSTS_PAR_REPONSE {
        bail!("message trop gros");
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
        bail!("message trop gros : {longueur} octets");
    }
    let mut octets = vec![0u8; longueur];
    reception.read_exact(&mut octets).await?;
    Ok(octets)
}

/// Clé réseau de l'appareil, distincte de la clé de compte, créée au premier lancement.
fn cle_reseau(dossier: &Path) -> Result<SecretKey> {
    let chemin: PathBuf = dossier.join("cle_reseau");
    if let Ok(octets) = std::fs::read(&chemin) {
        let octets: [u8; 32] = octets.try_into().map_err(|_| anyhow!("clé réseau corrompue"))?;
        return Ok(SecretKey::from_bytes(&octets));
    }
    let cle = SecretKey::generate();
    std::fs::write(&chemin, cle.to_bytes())?;
    Ok(cle)
}

/// Ouvre (ou crée) la base locale dans le dossier du nœud.
pub fn ouvrir_stockage(dossier: &Path) -> Result<Box<StockageSqlite>> {
    std::fs::create_dir_all(dossier)?;
    Ok(Box::new(StockageSqlite::ouvrir(
        dossier
            .join("donnees.sqlite")
            .to_str()
            .ok_or_else(|| anyhow!("chemin invalide"))?,
    )?))
}
