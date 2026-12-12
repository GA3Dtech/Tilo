//! Proof of meeting (security brief P0-4) and what a QR code may contain (P1-4).
//! Design: `docs/design/preuve-de-rencontre.md`.
//!
//! "Met in person" is a fact signed by both people at the same moment:
//!
//! 1. **A** shows a short-lived signed invitation (`rdv1…`, valid `INVITATION_EPHEMERE_MS`)
//!    carrying a fresh nonce.
//! 2. **B** scans it, makes its own ephemeral invitation (nonce B) and, over a direct connection
//!    (or by showing `rdm1…` when there is no network), sends it to A.
//! 3. Both screens show the same 4-digit short authentication string (`sas`), computed from both
//!    keys and both nonces: they compare it and confirm.
//! 4. B signs the `ContenuRencontre`, A countersigns it: the `Rencontre` is complete and both keep
//!    it. A nonce may complete with up to `RENCONTRES_PAR_INVITATION` different people.
//!
//! Long-lived invitations (`inv2…`, at most `INVITATION_DURABLE_MAX_MS`) are signed and dated
//! and only ever create an *online* contact.

use ed25519_dalek::Signature;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::identite::contexte;
use crate::limites::{
    ECART_HORLOGE_RENCONTRE_MS, INVITATION_DURABLE_MAX_MS, INVITATION_EPHEMERE_MS, NOM_MAX_CARACTERES,
};
use crate::limites::RENCONTRES_PAR_INVITATION;
use crate::{geohash, maintenant_ms, CleAuteur, Compte, Erreur, Identite, Invitation, Parrainage, Resultat};

/// Personal meeting invitation (QR code shown on demand, never printed).
pub const PREFIXE_INVITATION_EPHEMERE: &str = "rdv1";
/// B's signed half of a meeting, shown as a QR code when there is no network.
pub const PREFIXE_DEMI_RENCONTRE: &str = "rdm1";
/// Long-lived online invitation (may be sent by chat): creates an online contact only.
pub const PREFIXE_INVITATION_DURABLE: &str = "inv2";

pub type Nonce = [u8; 16];

pub fn nonce_aleatoire() -> Nonce {
    use rand::RngCore;
    let mut n = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut n);
    n
}

fn encoder_code(prefixe: &str, valeur: &impl Serialize) -> Resultat<String> {
    Ok(format!(
        "{prefixe}{}",
        data_encoding::BASE64URL_NOPAD.encode(&postcard::to_stdvec(valeur)?)
    ))
}

fn decoder_code<T: DeserializeOwned>(prefixe: &str, texte: &str) -> Resultat<T> {
    let corps = texte
        .trim()
        .strip_prefix(prefixe)
        .ok_or_else(|| Erreur::InvitationIllisible("préfixe manquant".into()))?;
    let octets = data_encoding::BASE64URL_NOPAD
        .decode(corps.as_bytes())
        .map_err(|e| Erreur::InvitationIllisible(e.to_string()))?;
    Ok(postcard::from_bytes(&octets)?)
}

fn verifier_nom_zone(nom: &str, zone: &str) -> Resultat<()> {
    if !geohash::zone_valide(zone) || nom.trim().is_empty() || nom.chars().count() > NOM_MAX_CARACTERES {
        return Err(Erreur::InvitationIllisible("nom ou zone invalide".into()));
    }
    Ok(())
}

// --- Ephemeral invitation (rdv1) ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuInvitationEphemere {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub nonce: Nonce,
    pub emise_le: u64,
    /// Network address, so that the scanner can answer at once. Personal: this code is shown
    /// on demand only and blanked after `INVITATION_EPHEMERE_MS`.
    pub adresse_reseau: Option<String>,
}

/// Shown as a QR code (`rdv1…`), signed under `tilo/invitation/1`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvitationEphemere {
    pub contenu: ContenuInvitationEphemere,
    pub signature: Signature,
}

impl InvitationEphemere {
    pub fn creer(identite: &Identite, nonce: Nonce, emise_le: u64, adresse_reseau: Option<String>) -> Resultat<Self> {
        let contenu = ContenuInvitationEphemere {
            cle: identite.cle_publique(),
            nom: identite.nom.clone(),
            zone: identite.zone.clone(),
            nonce,
            emise_le,
            adresse_reseau,
        };
        let signature = identite.signer_avec_contexte(contexte::INVITATION, &contenu)?;
        Ok(InvitationEphemere { contenu, signature })
    }

    /// Signature, name and zone, and freshness: `|maintenant − emise_le| ≤ INVITATION_EPHEMERE_MS`.
    pub fn verifier(&self, maintenant: u64) -> Resultat<()> {
        let c = &self.contenu;
        c.cle
            .verifier_avec_contexte(contexte::INVITATION, c, &self.signature)?;
        verifier_nom_zone(&c.nom, &c.zone)?;
        if maintenant.abs_diff(c.emise_le) > INVITATION_EPHEMERE_MS {
            return Err(Erreur::Refus("invitation expirée : demandez-lui de montrer un nouveau code".into()));
        }
        Ok(())
    }

    /// The contact data carried by this invitation (no sponsorships: they come with the summary).
    pub fn vers_invitation(&self) -> Invitation {
        Invitation {
            cle: self.contenu.cle,
            nom: self.contenu.nom.clone(),
            zone: self.contenu.zone.clone(),
            adresse_reseau: self.contenu.adresse_reseau.clone(),
            parrainages: vec![],
        }
    }

    pub fn encoder(&self) -> Resultat<String> {
        encoder_code(PREFIXE_INVITATION_EPHEMERE, self)
    }

    /// Parses only: the caller checks it with `verifier` (or `Compte::lire_invitation_rencontre`).
    pub fn decoder(texte: &str) -> Resultat<Self> {
        decoder_code(PREFIXE_INVITATION_EPHEMERE, texte)
    }
}

// --- Meeting ---

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuRencontre {
    /// The one who showed the QR code.
    pub a: CleAuteur,
    /// The one who scanned it.
    pub b: CleAuteur,
    pub nonce_a: Nonce,
    pub nonce_b: Nonce,
    /// B's clock, checked by A (± `ECART_HORLOGE_RENCONTRE_MS`).
    pub horodatage: u64,
}

impl ContenuRencontre {
    pub fn sas(&self) -> String {
        sas(&self.a, &self.b, &self.nonce_a, &self.nonce_b)
    }
}

/// A meeting signed by both people (same bytes, context `tilo/rencontre/1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rencontre {
    pub contenu: ContenuRencontre,
    pub signature_a: Signature,
    pub signature_b: Signature,
}

impl Rencontre {
    /// `blake3(postcard(contenu))`: what a sponsorship refers to.
    pub fn id(&self) -> [u8; 32] {
        *blake3::hash(&postcard::to_stdvec(&self.contenu).unwrap_or_default()).as_bytes()
    }

    pub fn verifier(&self) -> Resultat<()> {
        let c = &self.contenu;
        if c.a == c.b {
            return Err(Erreur::Refus("on ne se rencontre pas soi-même".into()));
        }
        c.a.verifier_avec_contexte(contexte::RENCONTRE, c, &self.signature_a)?;
        c.b.verifier_avec_contexte(contexte::RENCONTRE, c, &self.signature_b)
    }

    /// Is this a meeting between `x` and `y` (in either order)?
    pub fn entre(&self, x: &CleAuteur, y: &CleAuteur) -> bool {
        let c = &self.contenu;
        (c.a == *x && c.b == *y) || (c.a == *y && c.b == *x)
    }

    /// The other person, if `moi` took part.
    pub fn autre(&self, moi: &CleAuteur) -> Option<CleAuteur> {
        let c = &self.contenu;
        if c.a == *moi {
            Some(c.b)
        } else if c.b == *moi {
            Some(c.a)
        } else {
            None
        }
    }

    pub fn horodatage(&self) -> u64 {
        self.contenu.horodatage
    }
}

/// B's half: the content signed by B, plus B's own signed ephemeral invitation (who B is,
/// where to reach them). Sent over the network, or shown as `rdm1…` without network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemiRencontre {
    pub contenu: ContenuRencontre,
    pub signature_b: Signature,
    pub invitation_b: InvitationEphemere,
}

impl DemiRencontre {
    pub fn creer(identite: &Identite, invitation_a: &InvitationEphemere, invitation_b: &InvitationEphemere, maintenant: u64) -> Resultat<Self> {
        let contenu = ContenuRencontre {
            a: invitation_a.contenu.cle,
            b: identite.cle_publique(),
            nonce_a: invitation_a.contenu.nonce,
            nonce_b: invitation_b.contenu.nonce,
            horodatage: maintenant,
        };
        let signature_b = identite.signer_avec_contexte(contexte::RENCONTRE, &contenu)?;
        Ok(DemiRencontre {
            contenu,
            signature_b,
            invitation_b: invitation_b.clone(),
        })
    }

    /// B's invitation is genuine and fresh, matches the content, and B's signature is valid.
    pub fn verifier(&self, maintenant: u64) -> Resultat<()> {
        self.invitation_b.verifier(maintenant)?;
        let c = &self.contenu;
        if self.invitation_b.contenu.cle != c.b || self.invitation_b.contenu.nonce != c.nonce_b || c.a == c.b {
            return Err(Erreur::Refus("demi-rencontre incohérente".into()));
        }
        c.b.verifier_avec_contexte(contexte::RENCONTRE, c, &self.signature_b)
    }

    /// A countersigns.
    pub fn completer(&self, identite: &Identite) -> Resultat<Rencontre> {
        Ok(Rencontre {
            contenu: self.contenu.clone(),
            signature_a: identite.signer_avec_contexte(contexte::RENCONTRE, &self.contenu)?,
            signature_b: self.signature_b,
        })
    }

    pub fn encoder(&self) -> Resultat<String> {
        encoder_code(PREFIXE_DEMI_RENCONTRE, self)
    }

    pub fn decoder(texte: &str) -> Resultat<Self> {
        decoder_code(PREFIXE_DEMI_RENCONTRE, texte)
    }
}

/// Short authentication string: 4 digits both screens show, from both keys and both nonces.
/// A screenshot relayed live by an accomplice leads to different digits on the two screens.
pub fn sas(a: &CleAuteur, b: &CleAuteur, nonce_a: &Nonce, nonce_b: &Nonce) -> String {
    let mut h = blake3::Hasher::new();
    h.update(b"tilo/sas/1");
    h.update(&a.0);
    h.update(&b.0);
    h.update(nonce_a);
    h.update(nonce_b);
    let octets = h.finalize();
    let n = u32::from_le_bytes([octets.as_bytes()[0], octets.as_bytes()[1], octets.as_bytes()[2], octets.as_bytes()[3]]) % 10_000;
    format!("{n:04}")
}

/// SAS of a meeting between `a` (showed the code) and `b` (scanned it).
pub fn sas_invitations(a: &InvitationEphemere, b: &InvitationEphemere) -> String {
    sas(&a.contenu.cle, &b.contenu.cle, &a.contenu.nonce, &b.contenu.nonce)
}

// --- Long-lived online invitation (inv2) ---

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContenuInvitationDurable {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    pub emise_le: u64,
    pub expire_le: u64,
    /// Given privately (chat), so it may carry an address.
    pub adresse_reseau: Option<String>,
    pub parrainages: Vec<Parrainage>,
}

/// `inv2…`, signed under `tilo/invitation-durable/1`. Creates an online contact only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvitationDurable {
    pub contenu: ContenuInvitationDurable,
    pub signature: Signature,
}

impl InvitationDurable {
    pub fn creer(
        identite: &Identite,
        adresse_reseau: Option<String>,
        parrainages: Vec<Parrainage>,
        emise_le: u64,
        duree_ms: u64,
    ) -> Resultat<Self> {
        let contenu = ContenuInvitationDurable {
            cle: identite.cle_publique(),
            nom: identite.nom.clone(),
            zone: identite.zone.clone(),
            emise_le,
            expire_le: emise_le + duree_ms.min(INVITATION_DURABLE_MAX_MS),
            adresse_reseau,
            parrainages,
        };
        let signature = identite.signer_avec_contexte(contexte::INVITATION_DURABLE, &contenu)?;
        Ok(InvitationDurable { contenu, signature })
    }

    pub fn verifier(&self, maintenant: u64) -> Resultat<()> {
        let c = &self.contenu;
        c.cle
            .verifier_avec_contexte(contexte::INVITATION_DURABLE, c, &self.signature)?;
        verifier_nom_zone(&c.nom, &c.zone)?;
        if c.expire_le < c.emise_le || c.expire_le - c.emise_le > INVITATION_DURABLE_MAX_MS {
            return Err(Erreur::Refus("durée d'invitation invalide".into()));
        }
        if maintenant > c.expire_le || c.emise_le > maintenant + ECART_HORLOGE_RENCONTRE_MS {
            return Err(Erreur::Refus("invitation expirée".into()));
        }
        Ok(())
    }

    /// Contact data, keeping only the sponsorships that are authentic and concern this person.
    pub fn vers_invitation(&self) -> Invitation {
        let c = &self.contenu;
        Invitation {
            cle: c.cle,
            nom: c.nom.clone(),
            zone: c.zone.clone(),
            adresse_reseau: c.adresse_reseau.clone(),
            parrainages: c
                .parrainages
                .iter()
                .filter(|p| p.contenu.filleul == c.cle && p.verifier().is_ok())
                .cloned()
                .collect(),
        }
    }

    pub fn encoder(&self) -> Resultat<String> {
        encoder_code(PREFIXE_INVITATION_DURABLE, self)
    }

    pub fn decoder(texte: &str) -> Resultat<Self> {
        decoder_code(PREFIXE_INVITATION_DURABLE, texte)
    }
}

// --- The handshake, as decided by the account ---

/// Settings: my meeting nonces still valid (`rencontre_nonce:<hex>`) and, on the scanner's
/// side, the halves waiting for the other's countersignature (`rencontre_attente:<key hex>`).
const REGLAGE_NONCE: &str = "rencontre_nonce:";
const REGLAGE_ATTENTE: &str = "rencontre_attente:";

/// One of my nonces: when it was shown, and with whom it already completed a meeting.
#[derive(Serialize, Deserialize)]
struct EtatNonce {
    emise_le: u64,
    avec: Vec<CleAuteur>,
}

/// Scanner's side: my signed half, waiting for the countersignature.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attente {
    pub invitation_a: InvitationEphemere,
    pub demi: DemiRencontre,
}

/// "Who signed this and since when": what my own device can verify about the other person,
/// shown before anything is stored or sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Apercu {
    pub cle: CleAuteur,
    pub nom: String,
    pub zone: String,
    /// Six digits, same format as the linked-computer fingerprint.
    pub empreinte: String,
    pub deja_contact: bool,
    /// Already met with a signed `Rencontre`.
    pub deja_rencontre: bool,
    /// My met contacts who sponsored this person.
    pub parrains_connus: Vec<String>,
    /// Date of the oldest meeting countersigned by one of my met contacts, if any.
    pub connu_depuis: Option<u64>,
}

impl Apercu {
    /// "New to you: nobody you know has met this account".
    pub fn inconnu(&self) -> bool {
        !self.deja_contact && self.parrains_connus.is_empty() && self.connu_depuis.is_none()
    }
}

fn hex(octets: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(octets)
}

impl Compte {
    fn etat_nonce(&self, nonce: &Nonce) -> Resultat<Option<EtatNonce>> {
        Ok(self
            .depot
            .reglage(&format!("{REGLAGE_NONCE}{}", hex(nonce)))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    fn enregistrer_nonce(&mut self, nonce: &Nonce, etat: &EtatNonce) -> Resultat<()> {
        self.depot
            .definir_reglage(&format!("{REGLAGE_NONCE}{}", hex(nonce)), Some(&postcard::to_stdvec(etat)?))
    }

    /// "Meet someone": a fresh signed invitation to show as a QR code (`rdv1…`) for
    /// `INVITATION_EPHEMERE_MS`. The scanner uses it too, for its own half (nonce B).
    pub fn commencer_rencontre(&mut self, adresse_reseau: Option<String>) -> Resultat<InvitationEphemere> {
        let maintenant = maintenant_ms();
        for (cle, valeur) in self.depot.reglages(REGLAGE_NONCE)? {
            let expire = postcard::from_bytes::<EtatNonce>(&valeur)
                .map_or(true, |e| maintenant.saturating_sub(e.emise_le) > INVITATION_EPHEMERE_MS);
            if expire {
                self.depot.definir_reglage(&cle, None)?;
            }
        }
        let nonce = nonce_aleatoire();
        self.enregistrer_nonce(&nonce, &EtatNonce { emise_le: maintenant, avec: vec![] })?;
        InvitationEphemere::creer(&self.identite, nonce, maintenant, adresse_reseau)
    }

    /// Scanned a `rdv1…` code: genuine, fresh, and not mine.
    pub fn lire_invitation_rencontre(&self, texte: &str) -> Resultat<InvitationEphemere> {
        let invitation = InvitationEphemere::decoder(texte)?;
        invitation.verifier(maintenant_ms())?;
        if invitation.contenu.cle == self.cle() {
            return Err(Erreur::Refus("c'est votre propre code".into()));
        }
        Ok(invitation)
    }

    /// What I can verify myself about a person, from my contacts and the signed
    /// sponsorships they show me.
    pub fn apercu(&self, cle: &CleAuteur, nom: &str, zone: &str, parrainages: &[Parrainage]) -> Resultat<Apercu> {
        let contact = self.depot.contact(cle)?;
        let mut parrains_connus = Vec::new();
        let mut connu_depuis: Option<u64> = None;
        for p in parrainages.iter().take(crate::limites::SYNCHRO_PARRAINAGES_MAX) {
            if p.contenu.filleul != *cle || p.verifier().is_err() {
                continue;
            }
            if let Some(parrain) = self.depot.contact(&p.contenu.parrain)?.filter(|c| c.rencontre.is_some()) {
                if !parrains_connus.contains(&parrain.nom) {
                    parrains_connus.push(parrain.nom);
                }
                if let Some(date) = p.date_de_rencontre() {
                    connu_depuis = Some(connu_depuis.map_or(date, |d| d.min(date)));
                }
            }
        }
        Ok(Apercu {
            cle: *cle,
            nom: nom.to_string(),
            zone: zone.to_string(),
            empreinte: cle.empreinte(),
            deja_contact: contact.is_some(),
            deja_rencontre: contact.is_some_and(|c| c.rencontre.is_some()),
            parrains_connus,
            connu_depuis,
        })
    }

    pub fn apercu_invitation(&self, invitation: &InvitationEphemere, parrainages: &[Parrainage]) -> Resultat<Apercu> {
        let c = &invitation.contenu;
        self.apercu(&c.cle, &c.nom, &c.zone, parrainages)
    }

    /// Shower's side, before showing the SAS: `nonce_a` is one of my valid nonces with room
    /// left and not yet used with this person, and their invitation is genuine and fresh.
    pub fn verifier_arrivee(&self, nonce_a: &Nonce, invitation_b: &InvitationEphemere) -> Resultat<()> {
        let maintenant = maintenant_ms();
        invitation_b.verifier(maintenant)?;
        if invitation_b.contenu.cle == self.cle() {
            return Err(Erreur::Refus("on ne se rencontre pas soi-même".into()));
        }
        self.verifier_nonce(nonce_a, &invitation_b.contenu.cle, maintenant)
    }

    fn verifier_nonce(&self, nonce: &Nonce, avec: &CleAuteur, maintenant: u64) -> Resultat<()> {
        let etat = self
            .etat_nonce(nonce)?
            .filter(|e| maintenant.saturating_sub(e.emise_le) <= INVITATION_EPHEMERE_MS)
            .ok_or_else(|| Erreur::Refus("code de rencontre expiré ou inconnu : montrez-en un nouveau".into()))?;
        if etat.avec.contains(avec) {
            return Err(Erreur::Refus("ce code a déjà servi avec cette personne".into()));
        }
        if etat.avec.len() >= RENCONTRES_PAR_INVITATION {
            return Err(Erreur::Refus("ce code a déjà servi trop de fois : montrez-en un nouveau".into()));
        }
        Ok(())
    }

    /// Scanner's side, after both confirmed the SAS: signs my half. `invitation_b` is my own,
    /// from `commencer_rencontre`.
    pub fn repondre_rencontre(
        &mut self,
        invitation_a: &InvitationEphemere,
        invitation_b: &InvitationEphemere,
    ) -> Resultat<DemiRencontre> {
        let maintenant = maintenant_ms();
        invitation_a.verifier(maintenant)?;
        if invitation_a.contenu.cle == self.cle() {
            return Err(Erreur::Refus("c'est votre propre code".into()));
        }
        if invitation_b.contenu.cle != self.cle() || self.etat_nonce(&invitation_b.contenu.nonce)?.is_none() {
            return Err(Erreur::Refus("cette demi-rencontre n'est pas la vôtre".into()));
        }
        let demi = DemiRencontre::creer(&self.identite, invitation_a, invitation_b, maintenant)?;
        let attente = Attente {
            invitation_a: invitation_a.clone(),
            demi: demi.clone(),
        };
        self.depot.definir_reglage(
            &format!("{REGLAGE_ATTENTE}{}", invitation_a.contenu.cle.hex()),
            Some(&postcard::to_stdvec(&attente)?),
        )?;
        Ok(demi)
    }

    /// Without network: the code to show (`rdm1…`) so that the other person scans my half.
    /// They are added as an online contact meanwhile, so that the countersigned meeting comes
    /// back with their first sync answer.
    pub fn rencontre_par_code(&mut self, cle_a: &CleAuteur) -> Resultat<String> {
        let attente = self
            .attente(cle_a)?
            .ok_or_else(|| Erreur::Refus("aucune rencontre en cours avec cette personne".into()))?;
        if !self.est_contact(cle_a)? {
            self.ajouter_invitation(&attente.invitation_a.vers_invitation())?;
        }
        attente.demi.encoder()
    }

    pub(crate) fn oublier_attente(&mut self, cle_a: &CleAuteur) -> Resultat<()> {
        self.depot
            .definir_reglage(&format!("{REGLAGE_ATTENTE}{}", cle_a.hex()), None)
    }

    fn attente(&self, cle_a: &CleAuteur) -> Resultat<Option<Attente>> {
        Ok(self
            .depot
            .reglage(&format!("{REGLAGE_ATTENTE}{}", cle_a.hex()))?
            .and_then(|b| postcard::from_bytes(&b).ok()))
    }

    /// I signed my half of a meeting with this person and wait for their countersignature.
    pub fn rencontre_en_attente(&self, cle: &CleAuteur) -> Resultat<bool> {
        Ok(self.attente(cle)?.is_some())
    }

    /// Shower's side, scanned `rdm1…`: B's half, checked against my nonces (before the SAS
    /// and confirmation screen).
    pub fn lire_demi_rencontre(&self, texte: &str) -> Resultat<DemiRencontre> {
        let demi = DemiRencontre::decoder(texte)?;
        self.verifier_demi(&demi, maintenant_ms())?;
        Ok(demi)
    }

    fn verifier_demi(&self, demi: &DemiRencontre, maintenant: u64) -> Resultat<()> {
        demi.verifier(maintenant)?;
        let c = &demi.contenu;
        if c.a != self.cle() {
            return Err(Erreur::Refus("cette rencontre concerne quelqu'un d'autre".into()));
        }
        if maintenant.abs_diff(c.horodatage) > ECART_HORLOGE_RENCONTRE_MS {
            return Err(Erreur::Refus("l'heure des deux appareils diffère trop".into()));
        }
        self.verifier_nonce(&c.nonce_a, &c.b, maintenant)
    }

    /// Shower's side, after both confirmed the SAS: countersigns B's half. The meeting is
    /// complete; the contact is "met".
    pub fn conclure_rencontre(&mut self, demi: &DemiRencontre) -> Resultat<Rencontre> {
        let maintenant = maintenant_ms();
        self.verifier_demi(demi, maintenant)?;
        let rencontre = demi.completer(&self.identite)?;
        let c = &demi.contenu;
        if let Some(mut etat) = self.etat_nonce(&c.nonce_a)? {
            etat.avec.push(c.b);
            self.enregistrer_nonce(&c.nonce_a, &etat)?;
        }
        self.enregistrer_rencontre(&rencontre, Some(&demi.invitation_b.vers_invitation()))?;
        Ok(rencontre)
    }

    /// Scanner's side: the countersigned meeting came back (directly, or in a sync answer).
    pub fn finaliser_rencontre(&mut self, rencontre: &Rencontre) -> Resultat<()> {
        rencontre.verifier()?;
        let c = &rencontre.contenu;
        if c.b != self.cle() {
            return Err(Erreur::Refus("cette rencontre concerne quelqu'un d'autre".into()));
        }
        let attente = self.attente(&c.a)?;
        if attente.as_ref().is_some_and(|a| a.demi.contenu != *c) {
            return Err(Erreur::Refus("ce n'est pas la rencontre en cours".into()));
        }
        if attente.is_none() && !self.est_contact(&c.a)? {
            return Err(Erreur::Refus("aucune rencontre en cours avec cette personne".into()));
        }
        self.enregistrer_rencontre(rencontre, attente.map(|a| a.invitation_a.vers_invitation()).as_ref())
    }

    /// Records a valid meeting between me and the other person on their contact card
    /// (created if needed, keeping its group and level otherwise).
    pub(crate) fn enregistrer_rencontre(&mut self, rencontre: &Rencontre, invitation: Option<&Invitation>) -> Resultat<()> {
        let autre = rencontre
            .autre(&self.cle())
            .ok_or_else(|| Erreur::Refus("cette rencontre concerne quelqu'un d'autre".into()))?;
        if let Some(invitation) = invitation {
            self.ajouter_invitation(invitation)?;
        }
        let mut contact = self.depot.contact(&autre)?.ok_or(Erreur::AuteurInconnu)?;
        contact.rencontre = Some(rencontre.clone());
        contact.rencontre_en_vrai = true;
        self.depot.enregistrer_contact(&contact)?;
        self.oublier_attente(&autre)?;
        self.passage_rencontre(&autre)?;

        self.depot.definir_reglage(&crate::compte::cle_auteur_sujet(&autre), None)
    }

    /// Adds a contact from a long-lived online invitation (`inv2…`): online only, never "met".
    pub fn ajouter_invitation_durable(&mut self, texte: &str) -> Resultat<Invitation> {
        let durable = InvitationDurable::decoder(texte)?;
        durable.verifier(maintenant_ms())?;
        let invitation = durable.vers_invitation();
        self.ajouter_contact_en_ligne(&invitation)?;
        Ok(invitation)
    }

    /// My long-lived online invitation (`inv2…`), valid `duree_ms` (at most 30 days).
    pub fn invitation_durable(&self, adresse_reseau: Option<String>, duree_ms: u64) -> Resultat<String> {
        InvitationDurable::creer(
            &self.identite,
            adresse_reseau,
            self.depot.parrainages_recus()?,
            maintenant_ms(),
            duree_ms,
        )?
        .encoder()
    }
}

/// Both handshake halves at once, on one device (tests, simulation, demo): A shows, B scans,
/// both confirm. Returns the meeting and the SAS both screens showed.
pub fn se_rencontrer(a: &mut Compte, b: &mut Compte) -> Resultat<(Rencontre, String)> {
    let invitation_a = a.commencer_rencontre(None)?;
    let invitation_a = b.lire_invitation_rencontre(&invitation_a.encoder()?)?;
    let invitation_b = b.commencer_rencontre(None)?;
    a.verifier_arrivee(&invitation_a.contenu.nonce, &invitation_b)?;
    let code = sas_invitations(&invitation_a, &invitation_b);
    let demi = b.repondre_rencontre(&invitation_a, &invitation_b)?;
    let rencontre = a.conclure_rencontre(&demi)?;
    b.finaliser_rencontre(&rencontre)?;
    Ok((rencontre, code))
}

/// Tests only: a valid meeting between two bare identities (no account involved).
#[cfg(test)]
pub(crate) fn rencontre_entre(a: &Identite, b: &Identite) -> Rencontre {
    let maintenant = maintenant_ms();
    let ia = InvitationEphemere::creer(a, nonce_aleatoire(), maintenant, None).unwrap();
    let ib = InvitationEphemere::creer(b, nonce_aleatoire(), maintenant, None).unwrap();
    DemiRencontre::creer(b, &ia, &ib, maintenant).unwrap().completer(a).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limites::{INVITATION_DURABLE_MAX_MS, INVITATION_EPHEMERE_MS};

    const T: u64 = 1_900_000_000_000;

    fn id(nom: &str) -> Identite {
        Identite::generer(nom, 46.52, 6.63).unwrap()
    }

    fn rencontre(a: &Identite, b: &Identite) -> (InvitationEphemere, DemiRencontre) {
        let ia = InvitationEphemere::creer(a, nonce_aleatoire(), T, Some("adresse-a".into())).unwrap();
        let ib = InvitationEphemere::creer(b, nonce_aleatoire(), T + 1000, None).unwrap();
        (ia.clone(), DemiRencontre::creer(b, &ia, &ib, T + 2000).unwrap())
    }

    #[test]
    fn invitation_ephemere_aller_retour_et_expiration() {
        let alice = id("Alice");
        let inv = InvitationEphemere::creer(&alice, nonce_aleatoire(), T, Some("adr".into())).unwrap();
        let code = inv.encoder().unwrap();
        assert!(code.starts_with("rdv1"));
        let lue = InvitationEphemere::decoder(&code).unwrap();
        assert_eq!(lue, inv);
        assert!(lue.verifier(T + INVITATION_EPHEMERE_MS).is_ok());
        assert!(lue.verifier(T + INVITATION_EPHEMERE_MS + 1).is_err(), "expired");
        let mut falsifiee = lue.clone();
        falsifiee.contenu.nom = "Mallory".into();
        assert!(falsifiee.verifier(T).is_err());
        assert!(InvitationEphemere::decoder("inv1abc").is_err());
    }

    #[test]
    fn rencontre_signee_par_les_deux() {
        let (alice, bob) = (id("Alice"), id("Bob"));
        let (ia, demi) = rencontre(&alice, &bob);
        demi.verifier(T + 3000).unwrap();
        let code = demi.encoder().unwrap();
        assert!(code.starts_with("rdm1"));
        assert_eq!(DemiRencontre::decoder(&code).unwrap(), demi);
        let r = demi.completer(&alice).unwrap();
        r.verifier().unwrap();
        assert!(r.entre(&bob.cle_publique(), &alice.cle_publique()));
        assert_eq!(r.autre(&alice.cle_publique()), Some(bob.cle_publique()));
        assert_eq!(r.contenu.sas(), sas_invitations(&ia, &demi.invitation_b));
        assert_eq!(r.contenu.sas().len(), 4);
    }

    /// Each signed field is covered by each signature.
    #[test]
    fn champ_falsifie_casse_chaque_signature() {
        let (alice, bob) = (id("Alice"), id("Bob"));
        let r = rencontre(&alice, &bob).1.completer(&alice).unwrap();
        let carole = id("Carole").cle_publique();
        let falsifications: Vec<Box<dyn Fn(&mut ContenuRencontre)>> = vec![
            Box::new(|c| c.a = carole),
            Box::new(|c| c.b = carole),
            Box::new(|c| c.nonce_a[0] ^= 1),
            Box::new(|c| c.nonce_b[0] ^= 1),
            Box::new(|c| c.horodatage += 1),
        ];
        for f in falsifications {
            let mut x = r.clone();
            f(&mut x.contenu);
            assert!(x.verifier().is_err());
        }
        let mut x = r.clone();
        x.signature_a = x.signature_b;
        assert!(x.verifier().is_err(), "B's signature is not A's");
    }

    /// P0-3 style: a meeting signature is worth nothing under any other context.
    #[test]
    fn signature_de_rencontre_valable_pour_un_seul_contexte() {
        let (alice, bob) = (id("Alice"), id("Bob"));
        let r = rencontre(&alice, &bob).1.completer(&alice).unwrap();
        for autre in contexte::TOUS.iter().filter(|c| **c != contexte::RENCONTRE) {
            assert!(alice
                .cle_publique()
                .verifier_avec_contexte(autre, &r.contenu, &r.signature_a)
                .is_err());
        }
        assert_eq!(contexte::PARRAINAGE, "tilo/parrainage/2");
    }

    #[test]
    fn sas_differe_avec_un_autre_nonce() {
        let (a, b) = (id("A").cle_publique(), id("B").cle_publique());
        let (n1, n2) = (nonce_aleatoire(), nonce_aleatoire());
        assert_eq!(sas(&a, &b, &n1, &n2), sas(&a, &b, &n1, &n2));
        let differents = (0..20).filter(|_| sas(&a, &b, &n1, &nonce_aleatoire()) != sas(&a, &b, &n1, &n2)).count();
        assert!(differents >= 18);
    }

    #[test]
    fn invitation_durable_datee_et_bornee() {
        let alice = id("Alice");
        let inv = InvitationDurable::creer(&alice, Some("adr".into()), vec![], T, 2 * INVITATION_DURABLE_MAX_MS).unwrap();
        assert_eq!(inv.contenu.expire_le - inv.contenu.emise_le, INVITATION_DURABLE_MAX_MS, "capped");
        let lue = InvitationDurable::decoder(&inv.encoder().unwrap()).unwrap();
        assert!(lue.verifier(T + 1000).is_ok());
        assert!(lue.verifier(T + INVITATION_DURABLE_MAX_MS + 1).is_err());
        let mut longue = lue.clone();
        longue.contenu.expire_le += 1;
        assert!(longue.verifier(T).is_err());
    }

    #[test]
    fn decodage_d_octets_quelconques_sans_panique() {
        let mut graine: u64 = 0xbeef;
        for taille in [0usize, 1, 16, 100, 600] {
            for _ in 0..200 {
                let b: Vec<u8> = (0..taille)
                    .map(|_| {
                        graine ^= graine << 13;
                        graine ^= graine >> 7;
                        graine ^= graine << 17;
                        graine as u8
                    })
                    .collect();
                let texte = data_encoding::BASE64URL_NOPAD.encode(&b);
                let _ = InvitationEphemere::decoder(&format!("rdv1{texte}"));
                let _ = DemiRencontre::decoder(&format!("rdm1{texte}"));
                let _ = InvitationDurable::decoder(&format!("inv2{texte}"));
            }
        }
    }

    // --- The handshake through `Compte` ---

    use crate::{regler_heure_simulee, Groupe, Lien, StockageMemoire};

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap()
    }

    #[test]
    fn rencontre_en_un_scan() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        let (r, code) = se_rencontrer(&mut alice, &mut bob).unwrap();
        assert_eq!(code.len(), 4);
        for (moi, autre) in [(&alice, &bob), (&bob, &alice)] {
            let c = moi.contact(&autre.cle()).unwrap().unwrap();
            assert_eq!(c.rencontre.as_ref(), Some(&r));
            assert_eq!(c.groupe, Some(Groupe::Connaissances));
            assert!(!moi.rencontre_en_attente(&autre.cle()).unwrap());
        }
        let post = bob.publier("Salut", None, false, crate::Audience::tous()).unwrap();
        assert_eq!(alice.confiance(&post).unwrap().lien, Lien::Contact);
    }

    #[test]
    fn invitation_expiree_refusee() {
        let debut = 1_900_000_000_000;
        regler_heure_simulee(Some(debut));
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        let code = alice.commencer_rencontre(None).unwrap().encoder().unwrap();
        regler_heure_simulee(Some(debut + INVITATION_EPHEMERE_MS + 1));
        assert!(bob.lire_invitation_rencontre(&code).is_err(), "scanned too late");
        // Scanned in time, but countersigned too late.
        regler_heure_simulee(Some(debut));
        let ia = bob.lire_invitation_rencontre(&code).unwrap();
        let ib = bob.commencer_rencontre(None).unwrap();
        let demi = bob.repondre_rencontre(&ia, &ib).unwrap();
        regler_heure_simulee(Some(debut + INVITATION_EPHEMERE_MS + 1));
        assert!(alice.conclure_rencontre(&demi).is_err());
        assert!(!alice.est_contact(&bob.cle()).unwrap());
        regler_heure_simulee(None);
    }

    #[test]
    fn un_code_sert_une_fois_par_personne_et_dix_personnes_au_plus() {
        let mut alice = compte("Alice");
        let ia = alice.commencer_rencontre(None).unwrap();
        let demi_de = |nom: &str| {
            let mut b = compte(nom);
            let ib = b.commencer_rencontre(None).unwrap();
            (b.repondre_rencontre(&ia, &ib).unwrap(), b)
        };
        let (demi_bob, mut bob) = demi_de("Bob");
        alice.conclure_rencontre(&demi_bob).unwrap();
        assert!(alice.conclure_rencontre(&demi_bob).is_err(), "same person, same code");
        // Bob scans again and signs a new half: still refused on this code.
        let ib2 = bob.commencer_rencontre(None).unwrap();
        let demi2 = bob.repondre_rencontre(&ia, &ib2).unwrap();
        assert!(alice.conclure_rencontre(&demi2).is_err());
        for i in 1..RENCONTRES_PAR_INVITATION {
            alice.conclure_rencontre(&demi_de(&format!("Personne {i}")).0).unwrap();
        }
        let (onzieme, _) = demi_de("Onzième");
        assert!(alice.conclure_rencontre(&onzieme).is_err(), "11th person on one code");
        // A fresh code works again.
        let ia2 = alice.commencer_rencontre(None).unwrap();
        let mut b = compte("Nouvelle");
        let ib = b.commencer_rencontre(None).unwrap();
        alice.conclure_rencontre(&b.repondre_rencontre(&ia2, &ib).unwrap()).unwrap();
    }

    #[test]
    fn demi_rencontre_falsifiee_ou_pour_un_autre_refusee() {
        let (mut alice, mut bob, mut carole) = (compte("Alice"), compte("Bob"), compte("Carole"));
        let ia = alice.commencer_rencontre(None).unwrap();
        let ib = bob.commencer_rencontre(None).unwrap();
        let demi = bob.repondre_rencontre(&ia, &ib).unwrap();
        assert!(carole.conclure_rencontre(&demi).is_err(), "not shown by Carole");
        let mut faux = demi.clone();
        faux.contenu.horodatage += 1;
        assert!(alice.conclure_rencontre(&faux).is_err());
        let r = alice.conclure_rencontre(&demi).unwrap();
        assert!(carole.finaliser_rencontre(&r).is_err());
        // Bob cannot reuse Alice's code as if it were his.
        assert!(bob.repondre_rencontre(&ia, &ia).is_err());
    }

    /// Without network: B shows `rdm1`, A scans it; B gets the countersigned meeting with
    /// A's first sync answer.
    #[test]
    fn rencontre_en_deux_scans_completee_par_la_synchro() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        let ia = bob
            .lire_invitation_rencontre(&alice.commencer_rencontre(None).unwrap().encoder().unwrap())
            .unwrap();
        let ib = bob.commencer_rencontre(None).unwrap();
        let sas_bob = sas_invitations(&ia, &ib);
        bob.repondre_rencontre(&ia, &ib).unwrap();
        let code = bob.rencontre_par_code(&alice.cle()).unwrap();
        assert!(code.starts_with(PREFIXE_DEMI_RENCONTRE));
        assert!(bob.rencontre_en_attente(&alice.cle()).unwrap());
        let demi = alice.lire_demi_rencontre(&code).unwrap();
        assert_eq!(demi.contenu.sas(), sas_bob, "same digits on both screens");
        let apercu = alice.apercu_invitation(&demi.invitation_b, &[]).unwrap();
        assert!(apercu.inconnu());
        alice.conclure_rencontre(&demi).unwrap();
        assert!(alice.contact(&bob.cle()).unwrap().unwrap().rencontre_prouvee());
        assert!(!bob.contact(&alice.cle()).unwrap().unwrap().rencontre_prouvee());
        let d = bob.demande(alice.cle(), b"s", b"c").unwrap();
        bob.integrer(alice.cle(), alice.repondre(&d, b"s", b"c")).unwrap();
        assert!(bob.contact(&alice.cle()).unwrap().unwrap().rencontre_prouvee());
        assert!(!bob.rencontre_en_attente(&alice.cle()).unwrap());
    }

    #[test]
    fn invitation_durable_cree_un_contact_en_ligne() {
        let (mut alice, bob) = (compte("Alice"), compte("Bob"));
        let code = bob.invitation(Some("adr".into())).unwrap();
        assert!(code.starts_with("inv2"));
        alice.ajouter_contact(&code).unwrap();
        let c = alice.contact(&bob.cle()).unwrap().unwrap();
        assert!(!c.rencontre_en_vrai && c.rencontre.is_none());
        assert_eq!(c.adresse_reseau.as_deref(), Some("adr"));
        // The old unsigned format is refused.
        let ancienne = bob.invitation_brute(None).unwrap().encoder().unwrap();
        assert!(alice.ajouter_contact(&ancienne).is_err());
    }

    /// Contacts "met" before 0.7 stay in groups but must confirm with a signed meeting.
    #[test]
    fn contact_migre_a_confirmer() {
        let (mut alice, mut bob) = (compte("Alice"), compte("Bob"));
        alice.ajouter_invitation(&bob.invitation_brute(None).unwrap()).unwrap();
        let mut c = alice.contact(&bob.cle()).unwrap().unwrap();
        c.rencontre_en_vrai = true; // as migrated from schema 4
        alice.depot.enregistrer_contact(&c).unwrap();
        alice.classer(&bob.cle(), Some(Groupe::Famille), 1).unwrap();
        assert!(alice.contact(&bob.cle()).unwrap().unwrap().a_confirmer());
        let post = bob.publier("Salut", None, false, crate::Audience::tous()).unwrap();
        assert_eq!(alice.confiance(&post).unwrap().lien, Lien::ContactAConfirmer);
        assert!(alice.parrainer(&bob.invitation_brute(None).unwrap()).is_err());
        se_rencontrer(&mut bob, &mut alice).unwrap();
        let c = alice.contact(&bob.cle()).unwrap().unwrap();
        assert!(c.rencontre_prouvee() && !c.a_confirmer());
        assert_eq!((c.groupe, c.niveau), (Some(Groupe::Famille), 1), "group kept");
        alice.parrainer(&bob.invitation_brute(None).unwrap()).unwrap();
    }
}
