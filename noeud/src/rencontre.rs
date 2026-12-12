//! Proof of meeting over the network (protocol `tilo/rencontre/0`, design
//! `docs/design/preuve-de-rencontre.md`). All the rules live in `noyau::rencontre`.
//!
//! A shows a `rdv1…` code (`Noeud::montrer_rencontre`). B scans it and connects to A's address:
//! 1. `Bonjour`: B sends A's nonce, its own signed ephemeral invitation and its sponsorships;
//!    A checks them, remembers the incoming meeting and answers with its sponsorships. Both
//!    screens now show the other person and the same 4 digits.
//! 2. `Demi`: after B confirmed, B sends its signed half. A's handler waits (at most
//!    `ATTENTE_DECISION`) for A's own confirmation, countersigns and answers the `Rencontre`.
//!
//! This protocol accepts strangers by design, so it is rate-limited
//! (`RENCONTRES_RESEAU_PAR_MINUTE`) and keeps few incoming meetings in memory.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler};
use noyau::limites::{RENCONTRES_PAR_INVITATION, RENCONTRES_RESEAU_PAR_MINUTE};
use noyau::rencontre::{Apercu, Nonce, sas_invitations};
use noyau::{CleAuteur, DemiRencontre, InvitationEphemere, Parrainage, Rencontre};
use serde::{Deserialize, Serialize};

use super::{CompteParta, Noeud, decoder_adresse, ecrire, lire, verrou};

pub const ALPN_RENCONTRE: &[u8] = b"tilo/rencontre/0";
/// How long the shower's device waits for its person to confirm, once the half arrived.
const ATTENTE_DECISION: Duration = Duration::from_secs(120);
/// Incoming meetings kept in memory at most.
const ENTRANTES_MAX: usize = 2 * RENCONTRES_PAR_INVITATION;

#[derive(Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
enum MessageRencontre {
    Bonjour {
        nonce_a: Nonce,
        invitation_b: InvitationEphemere,
        parrainages: Vec<Parrainage>,
    },
    Demi(DemiRencontre),
}

#[derive(Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
enum ReponseRencontre {
    Bonjour { parrainages: Vec<Parrainage> },
    Rencontre(Rencontre),
    Refus(String),
}

/// Someone scanned my code: who they are, and the digits to compare.
#[derive(Clone, Debug)]
pub struct RencontreEntrante {
    pub apercu: Apercu,
    pub sas: String,
    /// My person's answer: `None` while undecided.
    pub decision: Option<bool>,
    arrivee: Instant,
}

/// I scanned someone's code: who they are, and the digits to compare.
#[derive(Clone, Debug)]
pub struct RencontreSortante {
    pub apercu: Apercu,
    pub sas: String,
    /// The other device answered (`false`: no network, use the two-scan fallback).
    pub en_ligne: bool,
    invitation_a: InvitationEphemere,
    invitation_b: InvitationEphemere,
}

/// Meetings in progress on this device.
#[derive(Default)]
pub(crate) struct EtatRencontres {
    entrantes: Mutex<Vec<RencontreEntrante>>,
    sortantes: Mutex<Vec<RencontreSortante>>,
    connexions: Mutex<VecDeque<Instant>>,
}

impl EtatRencontres {
    fn nettoyer(&self) {
        if let Ok(mut e) = self.entrantes.lock() {
            e.retain(|r| r.arrivee.elapsed() < Duration::from_millis(noyau::limites::INVITATION_EPHEMERE_MS));
        }
    }
}

impl Noeud {
    /// "Meet someone": my signed meeting code (`rdv1…`), with this device's address. Valid
    /// 10 minutes; the app blanks it after that.
    pub fn montrer_rencontre(&self) -> Result<String> {
        let adresse = self.adresse()?;
        Ok(verrou(&self.compte)?.commencer_rencontre(Some(adresse))?.encoder()?)
    }

    /// Scanned a `rdv1…` code: checks it, then says hello to the other device (when it can be
    /// reached) to exchange sponsorships. Nothing is signed yet.
    pub async fn scanner_rencontre(&self, code: &str) -> Result<RencontreSortante> {
        let adresse_moi = self.adresse().ok();
        let (invitation_a, invitation_b, mes_parrainages) = {
            let mut compte = verrou(&self.compte)?;
            let a = compte.lire_invitation_rencontre(code)?;
            let b = compte.commencer_rencontre(adresse_moi)?;
            (a, b, compte.parrainages_recus()?)
        };
        let bonjour = MessageRencontre::Bonjour {
            nonce_a: invitation_a.contenu.nonce,
            invitation_b: invitation_b.clone(),
            parrainages: mes_parrainages,
        };
        let (parrainages, en_ligne) = match tokio::time::timeout(
            Duration::from_secs(15),
            self.envoyer_rencontre(&invitation_a, &bonjour),
        )
        .await
        {
            Ok(Ok(ReponseRencontre::Bonjour { parrainages })) => (parrainages, true),
            Ok(Ok(ReponseRencontre::Refus(raison))) => bail!("{raison}"),
            Ok(Ok(ReponseRencontre::Rencontre(_))) => bail!("unexpected answer"),
            Ok(Err(e)) => {
                self.noter(false, format!("meeting: {e:#}"));
                (vec![], false)
            }
            Err(_) => {
                self.noter(false, "meeting: timed out");
                (vec![], false)
            }
        };
        let sortante = RencontreSortante {
            apercu: verrou(&self.compte)?.apercu_invitation(&invitation_a, &parrainages)?,
            sas: sas_invitations(&invitation_a, &invitation_b),
            en_ligne,
            invitation_a,
            invitation_b,
        };
        let mut sortantes = self.rencontres.sortantes.lock().map_err(|_| anyhow!("lock"))?;
        sortantes.retain(|s| s.apercu.cle != sortante.apercu.cle);
        sortantes.push(sortante.clone());
        Ok(sortante)
    }

    fn sortante(&self, cle_a: &CleAuteur) -> Result<RencontreSortante> {
        self.rencontres
            .sortantes
            .lock()
            .map_err(|_| anyhow!("lock"))?
            .iter()
            .find(|s| s.apercu.cle == *cle_a)
            .cloned()
            .ok_or_else(|| anyhow!("no meeting in progress with this person"))
    }

    /// The digits matched and my person confirmed: I sign my half and send it; the other
    /// device countersigns once its person confirmed too.
    pub async fn confirmer_rencontre(&self, cle_a: &CleAuteur) -> Result<Rencontre> {
        let s = self.sortante(cle_a)?;
        let demi = verrou(&self.compte)?.repondre_rencontre(&s.invitation_a, &s.invitation_b)?;
        let reponse = tokio::time::timeout(
            ATTENTE_DECISION + Duration::from_secs(15),
            self.envoyer_rencontre(&s.invitation_a, &MessageRencontre::Demi(demi)),
        )
        .await
        .map_err(|_| anyhow!("no answer: show your code instead"))??;
        match reponse {
            ReponseRencontre::Rencontre(rencontre) => {
                verrou(&self.compte)?.finaliser_rencontre(&rencontre)?;
                self.oublier_sortante(cle_a);
                Ok(rencontre)
            }
            ReponseRencontre::Refus(raison) => bail!("{raison}"),
            ReponseRencontre::Bonjour { .. } => bail!("unexpected answer"),
        }
    }

    /// No network: signs my half (if not yet done) and returns the `rdm1…` code to show, for
    /// the other person to scan. The meeting completes at my next sync with them.
    pub fn code_rencontre_sans_reseau(&self, cle_a: &CleAuteur) -> Result<String> {
        let s = self.sortante(cle_a)?;
        let mut compte = verrou(&self.compte)?;
        if !compte.rencontre_en_attente(cle_a)? {
            compte.repondre_rencontre(&s.invitation_a, &s.invitation_b)?;
        }
        Ok(compte.rencontre_par_code(cle_a)?)
    }

    fn oublier_sortante(&self, cle_a: &CleAuteur) {
        if let Ok(mut s) = self.rencontres.sortantes.lock() {
            s.retain(|x| x.apercu.cle != *cle_a);
        }
    }

    async fn envoyer_rencontre(
        &self,
        invitation_a: &InvitationEphemere,
        message: &MessageRencontre,
    ) -> Result<ReponseRencontre> {
        let adresse = invitation_a
            .contenu
            .adresse_reseau
            .as_deref()
            .ok_or_else(|| anyhow!("this code carries no network address"))?;
        let connexion = self.endpoint().connect(decoder_adresse(adresse)?, ALPN_RENCONTRE).await?;
        let (mut envoi, mut reception) = connexion.open_bi().await?;
        ecrire(&mut envoi, &postcard::to_stdvec(message)?).await?;
        envoi.finish()?;
        let reponse = postcard::from_bytes(&lire(&mut reception).await?)?;
        connexion.close(0u32.into(), b"merci");
        Ok(reponse)
    }

    /// People who scanned my code and wait for my decision (shown while my code is displayed).
    pub fn rencontres_entrantes(&self) -> Vec<RencontreEntrante> {
        self.rencontres.nettoyer();
        self.rencontres
            .entrantes
            .lock()
            .map(|e| e.iter().filter(|r| r.decision.is_none()).cloned().collect())
            .unwrap_or_default()
    }

    /// My person compared the digits: accept (countersign when their half arrives) or refuse.
    pub fn decider_rencontre(&self, cle_b: &CleAuteur, oui: bool) -> Result<()> {
        let mut entrantes = self.rencontres.entrantes.lock().map_err(|_| anyhow!("lock"))?;
        let entree = entrantes
            .iter_mut()
            .find(|r| r.apercu.cle == *cle_b)
            .ok_or_else(|| anyhow!("no meeting in progress with this person"))?;
        entree.decision = Some(oui);
        Ok(())
    }
}

/// Answers meeting handshakes from people who scanned my code.
#[derive(Clone)]
pub(crate) struct ServiceRencontre {
    pub(crate) compte: CompteParta,
    pub(crate) etat: Arc<EtatRencontres>,
}

impl std::fmt::Debug for ServiceRencontre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServiceRencontre")
    }
}

impl ProtocolHandler for ServiceRencontre {
    async fn accept(&self, connexion: Connection) -> Result<(), AcceptError> {
        let (mut envoi, mut reception) = connexion.accept_bi().await?;
        let reponse = match self.traiter(&mut reception).await {
            Ok(r) => r,
            Err(e) => ReponseRencontre::Refus(e.to_string()),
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

impl ServiceRencontre {
    fn limiter(&self) -> Result<()> {
        let mut connexions = self.etat.connexions.lock().map_err(|_| anyhow!("lock"))?;
        while connexions
            .front()
            .is_some_and(|t| t.elapsed() > Duration::from_secs(60))
        {
            connexions.pop_front();
        }
        if connexions.len() >= RENCONTRES_RESEAU_PAR_MINUTE {
            bail!("too many meeting requests, try again in a minute");
        }
        connexions.push_back(Instant::now());
        Ok(())
    }

    async fn traiter(&self, reception: &mut iroh::endpoint::RecvStream) -> Result<ReponseRencontre> {
        self.limiter()?;
        match postcard::from_bytes(&lire(reception).await?)? {
            MessageRencontre::Bonjour {
                nonce_a,
                invitation_b,
                parrainages,
            } => {
                let (apercu, sas, mes_parrainages) = {
                    let compte = verrou(&self.compte)?;
                    compte.verifier_arrivee(&nonce_a, &invitation_b)?;
                    // The SAS is computed from my own invitation's key and nonce.
                    let sas = noyau::rencontre::sas(&compte.cle(), &invitation_b.contenu.cle, &nonce_a, &invitation_b.contenu.nonce);
                    (
                        compte.apercu_invitation(&invitation_b, &parrainages)?,
                        sas,
                        compte.parrainages_recus()?,
                    )
                };
                self.etat.nettoyer();
                let mut entrantes = self.etat.entrantes.lock().map_err(|_| anyhow!("lock"))?;
                entrantes.retain(|r| r.apercu.cle != apercu.cle);
                if entrantes.len() >= ENTRANTES_MAX {
                    bail!("too many meetings in progress");
                }
                entrantes.push(RencontreEntrante {
                    apercu,
                    sas,
                    decision: None,
                    arrivee: Instant::now(),
                });
                Ok(ReponseRencontre::Bonjour {
                    parrainages: mes_parrainages,
                })
            }
            MessageRencontre::Demi(demi) => {
                let cle_b = demi.contenu.b;
                let debut = Instant::now();
                loop {
                    let decision = self
                        .etat
                        .entrantes
                        .lock()
                        .map_err(|_| anyhow!("lock"))?
                        .iter()
                        .find(|r| r.apercu.cle == cle_b)
                        .map(|r| r.decision)
                        .ok_or_else(|| anyhow!("no meeting in progress with this person"))?;
                    match decision {
                        Some(true) => break,
                        Some(false) => {
                            self.oublier(&cle_b);
                            bail!("the other person declined");
                        }
                        None if debut.elapsed() > ATTENTE_DECISION => bail!("the other person did not confirm"),
                        None => tokio::time::sleep(Duration::from_millis(200)).await,
                    }
                }
                let rencontre = verrou(&self.compte)?.conclure_rencontre(&demi);
                self.oublier(&cle_b);
                Ok(ReponseRencontre::Rencontre(rencontre?))
            }
        }
    }

    fn oublier(&self, cle_b: &CleAuteur) {
        if let Ok(mut e) = self.etat.entrantes.lock() {
            e.retain(|r| r.apercu.cle != *cle_b);
        }
    }
}
