//! Community mailbox over Iroh (`docs/design/points-tilo.md` §7, step 18).
//!
//! Protocol `tilo/boite/1`, one `DemandeBoite` and one `ReponseBoite` per stream. All the
//! rules (which points are served, proof of work, limits, expiry, collection proofs) live in
//! `noyau::boite`; this file only transports and persists.
//!
//! - Relay side: `BoiteCommunautaire::demarrer` runs a mailbox (no account needed). Its state
//!   is saved in `<dossier>/boite.postcard` after every change.
//! - Phone side: `Noeud::echanger_avec_boites`, called at the end of each sync round, visits the
//!   mailboxes of my points, of my passage contacts' points and of my waiting envelopes:
//!   publishes my points' state, deposits my envelopes, collects mine.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use iroh::endpoint::{Connection, presets};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr};
use noyau::boite::{AnnonceBoite, Boite, DemandeBoite, ReponseBoite};

use crate::{Mode, Noeud, cle_reseau, decoder_adresse, ecrire, encoder_adresse, lire, verrou};

pub const ALPN_BOITE: &[u8] = b"tilo/boite/1";
const FICHIER_BOITE: &str = "boite.postcard";

/// A community mailbox: an endpoint and the mailbox state.
pub struct BoiteCommunautaire {
    router: Router,
    etat: Arc<Mutex<Boite>>,
}

#[derive(Clone)]
struct ServiceBoite {
    etat: Arc<Mutex<Boite>>,
    fichier: PathBuf,
}

impl std::fmt::Debug for ServiceBoite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServiceBoite")
    }
}

impl ProtocolHandler for ServiceBoite {
    async fn accept(&self, connexion: Connection) -> Result<(), AcceptError> {
        // Several requests per connection, one stream each.
        while let Ok((mut envoi, mut reception)) = connexion.accept_bi().await {
            let reponse = match lire(&mut reception).await {
                Ok(octets) => match postcard::from_bytes::<DemandeBoite>(&octets) {
                    Ok(demande) => self.traiter(demande),
                    Err(_) => ReponseBoite::Refus("request unreadable".into()),
                },
                Err(e) => ReponseBoite::Refus(e.to_string()),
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

impl ServiceBoite {
    fn traiter(&self, demande: DemandeBoite) -> ReponseBoite {
        let Ok(mut boite) = self.etat.lock() else {
            return ReponseBoite::Refus("mailbox lock".into());
        };
        let modifie = matches!(demande, DemandeBoite::Publier(_) | DemandeBoite::Deposer(_));
        let reponse = boite.traiter(demande, noyau::maintenant_ms());
        if modifie {
            if let Ok(octets) = postcard::to_stdvec(&*boite) {
                let _ = std::fs::write(&self.fichier, octets);
            }
        }
        reponse
    }
}

impl BoiteCommunautaire {
    /// Starts (or resumes) the mailbox for `url` in `dossier`.
    pub async fn demarrer(dossier: &Path, url: &str, travail_bits: u32, mode: Mode, port: Option<u16>) -> Result<Self> {
        std::fs::create_dir_all(dossier)?;
        let fichier = dossier.join(FICHIER_BOITE);
        let boite = match std::fs::read(&fichier) {
            Ok(octets) => {
                let mut b: Boite = postcard::from_bytes(&octets).map_err(|_| anyhow!("mailbox file unreadable"))?;
                if b.url != url {
                    bail!("this folder serves another mailbox: {}", b.url);
                }
                b.travail_bits = travail_bits;
                b
            }
            Err(_) => Boite::nouvelle(url, travail_bits)?,
        };
        let etat = Arc::new(Mutex::new(boite));
        let mut constructeur = match mode {
            Mode::Internet => Endpoint::builder(presets::N0),
            Mode::Local => Endpoint::builder(presets::N0DisableRelay),
        }
        .secret_key(cle_reseau(dossier)?);
        if let Some(port) = port {
            constructeur = constructeur.bind_addr(format!("0.0.0.0:{port}"))?;
        }
        let endpoint = constructeur.bind().await?;
        let router = Router::builder(endpoint)
            .accept(
                ALPN_BOITE,
                ServiceBoite {
                    etat: etat.clone(),
                    fichier,
                },
            )
            .spawn();
        Ok(BoiteCommunautaire { router, etat })
    }

    /// Network address, as the announcement gives it.
    pub fn adresse(&self) -> Result<String> {
        let endpoint = self.router.endpoint();
        let mut adresse = endpoint.addr();
        for socket in endpoint.bound_sockets() {
            if !socket.ip().is_unspecified() {
                adresse = adresse.with_ip_addr(socket);
            }
        }
        encoder_adresse(&adresse)
    }

    /// What the operator serves at `<url>/.well-known/tilo-boite.json`.
    pub fn annonce(&self) -> Result<AnnonceBoite> {
        Ok(AnnonceBoite {
            url: self.etat.lock().map_err(|_| anyhow!("lock"))?.url.clone(),
            adresse: self.adresse()?,
        })
    }

    /// Points served and envelopes waiting (for the operator's log).
    pub fn etat(&self) -> Result<(usize, usize)> {
        let mut b = self.etat.lock().map_err(|_| anyhow!("lock"))?;
        b.purger(noyau::maintenant_ms());
        Ok((b.nombre_points(), b.nombre_enveloppes()))
    }

    pub async fn attendre_en_ligne(&self, delai: Duration) {
        let _ = tokio::time::timeout(delai, self.router.endpoint().online()).await;
    }

    pub async fn arreter(self) -> Result<()> {
        self.router.shutdown().await.map_err(|e| anyhow!("{e}"))?;
        Ok(())
    }
}

/// One request on an open connection.
async fn demander(connexion: &Connection, demande: &DemandeBoite) -> Result<ReponseBoite> {
    let (mut envoi, mut reception) = connexion.open_bi().await?;
    ecrire(&mut envoi, &postcard::to_stdvec(demande)?).await?;
    envoi.finish()?;
    Ok(postcard::from_bytes(&lire(&mut reception).await?)?)
}

/// What one visit to a mailbox did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisiteBoite {
    pub points_publies: usize,
    pub enveloppes_deposees: usize,
    pub enveloppes_recues: usize,
}

impl Noeud {
    /// Reads the public state of a point from a mailbox (a scanner fetching the newest
    /// revision). Nothing is integrated: the caller decides.
    pub async fn lire_dans_boite(&self, url: &str, id: noyau::IdPoint) -> Result<Option<noyau::points_compte::EtatPoint>> {
        let adresse = self.adresse_de_boite(url)?;
        let connexion = self.endpoint().connect(adresse, ALPN_BOITE).await?;
        let reponse = demander(&connexion, &DemandeBoite::Lire(id)).await?;
        connexion.close(0u32.into(), b"merci");
        match reponse {
            ReponseBoite::Etat(etat) => Ok(etat),
            ReponseBoite::Refus(r) => bail!("mailbox refused: {r}"),
            _ => bail!("unexpected answer"),
        }
    }

    fn adresse_de_boite(&self, url: &str) -> Result<EndpointAddr> {
        let adresse = verrou(&self.compte)?
            .adresse_boite(url)?
            .ok_or_else(|| anyhow!("unknown address for mailbox {url}"))?;
        decoder_adresse(&adresse)
    }

    /// Visits one mailbox: publish my points listing it, deposit my envelopes, collect mine.
    pub async fn visiter_boite(&self, url: &str) -> Result<VisiteBoite> {
        let adresse = self.adresse_de_boite(url)?;
        let (etats, enveloppes, releve) = {
            let compte = verrou(&self.compte)?;
            (
                compte.points_pour_boite(url)?,
                compte.enveloppes_pour_boite(url)?,
                compte.releve(url)?,
            )
        };
        let connexion = self.endpoint().connect(adresse, ALPN_BOITE).await?;
        let mut visite = VisiteBoite::default();
        if !etats.is_empty() {
            match demander(&connexion, &DemandeBoite::Publier(etats)).await? {
                ReponseBoite::Acceptes(n) => visite.points_publies = n,
                ReponseBoite::Refus(r) => self.noter(false, format!("mailbox {url}: publish refused: {r}")),
                _ => {}
            }
        }
        if !enveloppes.is_empty() {
            match demander(&connexion, &DemandeBoite::Deposer(enveloppes)).await? {
                ReponseBoite::Acceptes(n) => visite.enveloppes_deposees = n,
                ReponseBoite::Refus(r) => self.noter(false, format!("mailbox {url}: deposit refused: {r}")),
                _ => {}
            }
        }
        match demander(&connexion, &DemandeBoite::Relever(releve)).await? {
            ReponseBoite::Enveloppes(recues) => {
                let mut compte = verrou(&self.compte)?;
                visite.enveloppes_recues = compte.recevoir_enveloppes(recues, None)?.len();
            }
            ReponseBoite::Refus(r) => self.noter(false, format!("mailbox {url}: collection refused: {r}")),
            _ => {}
        }
        connexion.close(0u32.into(), b"merci");
        Ok(visite)
    }

    /// Visits every mailbox I need (end of a sync round). Returns the envelopes received.
    pub async fn echanger_avec_boites(&self) -> Result<usize> {
        let urls = verrou(&self.compte)?.boites_a_visiter()?;
        let mut total = 0;
        for url in urls {
            match tokio::time::timeout(Duration::from_secs(15), self.visiter_boite(&url)).await {
                Ok(Ok(v)) => {
                    total += v.enveloppes_recues;
                    self.noter(
                        true,
                        format!(
                            "mailbox {url}: {} point(s) published, {} envelope(s) deposited, {} received",
                            v.points_publies, v.enveloppes_deposees, v.enveloppes_recues
                        ),
                    );
                }
                Ok(Err(e)) => self.noter(false, format!("mailbox {url}: {e:#}")),
                Err(_) => self.noter(false, format!("mailbox {url}: timed out")),
            }
        }
        Ok(total)
    }
}
