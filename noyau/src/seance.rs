//! Assembly sessions and the rotating presence QR (`docs/design/points-tilo.md` §10, step 10).
//!
//! Goal: **one ballot per key, cast by someone physically present**, without any server
//! (an association's general meeting, a parents' evening, a neighbourhood assembly).
//!
//! - The organiser signs a session (`Seance`, context `tilo/seance/1`) naming a fresh session
//!   key, the question and its options, the time span and the rotation step (30 s).
//! - The session device (organiser's phone or linked computer) shows `pz1.<session + token>`,
//!   re-rendered every step. The token (`JetonPresence`, context `tilo/presence/1`) is signed
//!   by the session key over (session, window).
//! - A voter scans it, chooses, and hands a ballot (`BulletinSeance`, context
//!   `tilo/bulletin/2`) carrying the token to the session device. The device accepts it only
//!   while its own clock is within the token's window + `SEANCE_TOLERANCE_MS`, one per key.
//! - At closing, the organiser signs the result (`ResultatSeance`, context
//!   `tilo/resultat-seance/1`): counts, the fingerprint of every ballot counted, the headcount
//!   typed in the room and, with a roll (`registre`), how many ballots came from keys outside
//!   it. Each voter checks their ballot is listed.
//!
//! Counter-checks against key farms and forwarded tokens: the headcount ("52 ballots,
//! 50 people counted" is flagged), the optional roll of members' keys, and the short window
//! (a forwarded photo must be relayed live and used within about 90 s).
//!
//! Ballots are signed and open, like a show of hands (owner's decision 9). Deviation from the
//! design note: the question travels in the signed session itself rather than in a separate
//! `Assemblee` point, so a session needs no point and no change to point quotas.
//! The network part (ephemeral session endpoint, ballots to the session device, step 20) is
//! not built yet: the session device's logic is here, transport-independent.

use ed25519_dalek::{Signature, Signer, SigningKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::identite::{contexte, message_signe};
use crate::limites::*;
use crate::{maintenant_ms, CleAuteur, Compte, Erreur, Identite, Resultat};

/// Prefix of the presence code shown on the room's screen.
pub const PREFIXE_PRESENCE: &str = "pz1.";
pub const VERSION_SEANCE: u8 = 1;
const PREFIXE_MON_BULLETIN: &str = "seance_bulletin:";

fn refus(texte: &str) -> Erreur {
    Erreur::Refus(texte.to_string())
}

/// Identifier of a session: `blake3(postcard(content))[..16]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct IdSeance(pub [u8; 16]);

impl IdSeance {
    pub fn hex(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuSeance {
    pub version: u8,
    pub organisateur: CleAuteur,
    pub nom_organisateur: String,
    /// Fresh key for this session only: it signs the presence tokens.
    pub cle_seance: CleAuteur,
    pub question: String,
    pub options: Vec<String>,
    pub debut: u64,
    pub fin: u64,
    /// Rotation step of the presence code, in seconds.
    pub pas_s: u16,
    /// Optional hash of the members' key list (roll): only those ballots count.
    pub registre: Option<[u8; 32]>,
    /// Optional ephemeral endpoint of the session device (venue network, session only).
    pub adresse_seance: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seance {
    pub contenu: ContenuSeance,
    pub signature: Signature,
}

impl Seance {
    pub fn id(&self) -> IdSeance {
        let mut id = [0u8; 16];
        id.copy_from_slice(&blake3::hash(&postcard::to_stdvec(&self.contenu).unwrap_or_default()).as_bytes()[..16]);
        IdSeance(id)
    }

    pub fn verifier(&self) -> Resultat<()> {
        let c = &self.contenu;
        if c.version != VERSION_SEANCE {
            return Err(refus("version de séance inconnue"));
        }
        let duree = c.fin.saturating_sub(c.debut);
        if !(SEANCE_DUREE_MIN_MS..=SEANCE_DUREE_MAX_MS).contains(&duree) {
            return Err(refus("une séance dure de 10 minutes à 12 heures"));
        }
        if !(SEANCE_PAS_MIN_S..=SEANCE_PAS_MAX_S).contains(&c.pas_s) {
            return Err(refus("pas de rotation invalide"));
        }
        if c.question.trim().is_empty() || c.question.chars().count() > VOTATION_QUESTION_MAX_CARACTERES {
            return Err(refus("question vide ou trop longue"));
        }
        if c.options.len() < POINT_OPTIONS_MIN
            || c.options.len() > VOTATION_OPTIONS_MAX
            || c.options
                .iter()
                .any(|o| o.trim().is_empty() || o.chars().count() > VOTATION_OPTION_MAX_CARACTERES)
        {
            return Err(refus("de 2 à 5 options"));
        }
        if c.nom_organisateur.trim().is_empty() || c.nom_organisateur.chars().count() > NOM_MAX_CARACTERES {
            return Err(refus("nom vide ou trop long"));
        }
        c.organisateur
            .verifier_avec_contexte(contexte::SEANCE, c, &self.signature)
    }

    /// Window number of a time.
    pub fn fenetre(&self, t: u64) -> u64 {
        t / (self.contenu.pas_s as u64 * 1000)
    }
}

/// The token on the room's screen: the session key's signature over (session, window).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JetonPresence {
    pub seance: IdSeance,
    pub fenetre: u64,
    pub signature: Signature,
}

impl JetonPresence {
    pub fn verifier(&self, seance: &Seance) -> Resultat<()> {
        if self.seance != seance.id() {
            return Err(refus("jeton d'une autre séance"));
        }
        seance
            .contenu
            .cle_seance
            .verifier_avec_contexte(contexte::PRESENCE, &(self.seance, self.fenetre), &self.signature)
    }
}

/// What the presence QR holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodePresence {
    pub seance: Seance,
    pub jeton: JetonPresence,
}

impl CodePresence {
    pub fn encoder(&self) -> Resultat<String> {
        let octets = postcard::to_stdvec(self)?;
        Ok(format!("{PREFIXE_PRESENCE}{}", data_encoding::BASE64URL_NOPAD.encode(&octets)))
    }

    /// Parses and checks the organiser's and the session key's signatures.
    pub fn decoder(texte: &str) -> Resultat<Self> {
        let corps = texte
            .trim()
            .rsplit('#')
            .next()
            .unwrap_or("")
            .strip_prefix(PREFIXE_PRESENCE)
            .ok_or_else(|| refus("ce n'est pas un code de présence"))?;
        if corps.len() > POINT_DECODE_MAX_OCTETS {
            return Err(refus("code de présence trop long"));
        }
        let octets = data_encoding::BASE64URL_NOPAD
            .decode(corps.as_bytes())
            .map_err(|_| refus("code de présence illisible"))?;
        let code: CodePresence = postcard::from_bytes(&octets)?;
        code.seance.verifier()?;
        code.jeton.verifier(&code.seance)?;
        Ok(code)
    }
}

/// The signed part of an assembly ballot (`tilo/bulletin/2`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuBulletinSeance {
    pub seance: IdSeance,
    pub votant: CleAuteur,
    pub choix: u8,
    pub horodatage: u64,
    /// The presence token scanned in the room.
    pub jeton: JetonPresence,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulletinSeance {
    pub contenu: ContenuBulletinSeance,
    pub signature: Signature,
}

impl BulletinSeance {
    pub fn verifier(&self) -> Resultat<()> {
        self.contenu
            .votant
            .verifier_avec_contexte(contexte::BULLETIN_2, &self.contenu, &self.signature)
    }
}

/// The signed result of a session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenuResultatSeance {
    pub seance: IdSeance,
    pub organisateur: CleAuteur,
    pub cloture: u64,
    /// Votes per option (ballots inside the roll, when there is one).
    pub voix: Vec<u32>,
    /// Fingerprints of every ballot accepted, sorted.
    pub bulletins: Vec<[u8; 32]>,
    /// Ballots from keys outside the roll (shown apart, not counted in `voix`).
    pub hors_registre: u32,
    /// People counted in the room by the organiser (show of hands), if typed.
    pub effectif: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatSeance {
    pub contenu: ContenuResultatSeance,
    pub signature: Signature,
}

impl ResultatSeance {
    pub fn verifier(&self, seance: &Seance) -> Resultat<()> {
        let c = &self.contenu;
        if c.seance != seance.id() || c.organisateur != seance.contenu.organisateur {
            return Err(refus("résultat d'une autre séance"));
        }
        c.organisateur
            .verifier_avec_contexte(contexte::RESULTAT_SEANCE, c, &self.signature)
    }

    /// More ballots than people counted in the room: to flag.
    pub fn exces(&self) -> Option<u32> {
        let n = self.contenu.bulletins.len() as u32;
        self.contenu.effectif.filter(|e| n > *e).map(|e| n - e)
    }
}

/// Fingerprint of an assembly ballot, as listed in the signed result.
pub fn empreinte_bulletin_seance(b: &BulletinSeance) -> [u8; 32] {
    *blake3::hash(&postcard::to_stdvec(b).unwrap_or_default()).as_bytes()
}

/// Hash of a roll of members' keys (order does not matter).
pub fn empreinte_registre(cles: &[CleAuteur]) -> [u8; 32] {
    let mut triees = cles.to_vec();
    triees.sort();
    triees.dedup();
    *blake3::hash(&postcard::to_stdvec(&triees).unwrap_or_default()).as_bytes()
}

/// Why a ballot was refused by the session device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusBulletin {
    Invalide,
    AutreSeance,
    HorsSeance,
    /// The token's window is over (forwarded photo, late).
    JetonPerime,
    DejaVote,
}

/// The session device's state (organiser side). Keeps the session key in memory only.
#[derive(Clone)]
pub struct SessionAssemblee {
    pub seance: Seance,
    cle: SigningKey,
    pub bulletins: Vec<BulletinSeance>,
    registre: Option<Vec<CleAuteur>>,
}

impl SessionAssemblee {
    /// Opens a session from `debut` for `duree_ms`. `registre`: members' keys, if the
    /// association keeps a roll.
    #[allow(clippy::too_many_arguments)]
    pub fn ouvrir(
        organisateur: &Identite,
        question: &str,
        options: Vec<String>,
        debut: u64,
        duree_ms: u64,
        registre: Option<Vec<CleAuteur>>,
        adresse_seance: Option<String>,
    ) -> Resultat<Self> {
        let mut secret = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut secret);
        let cle = SigningKey::from_bytes(&secret);
        let contenu = ContenuSeance {
            version: VERSION_SEANCE,
            organisateur: organisateur.cle_publique(),
            nom_organisateur: organisateur.nom.clone(),
            cle_seance: CleAuteur(cle.verifying_key().to_bytes()),
            question: question.trim().to_string(),
            options: options.into_iter().map(|o| o.trim().to_string()).collect(),
            debut,
            fin: debut + duree_ms,
            pas_s: SEANCE_PAS_S,
            registre: registre.as_deref().map(empreinte_registre),
            adresse_seance,
        };
        let signature = organisateur.signer_avec_contexte(contexte::SEANCE, &contenu)?;
        let seance = Seance { contenu, signature };
        seance.verifier()?;
        Ok(SessionAssemblee {
            seance,
            cle,
            bulletins: vec![],
            registre,
        })
    }

    /// The code to show now (re-rendered at every step).
    pub fn code(&self, maintenant: u64) -> Resultat<String> {
        let id = self.seance.id();
        let fenetre = self.seance.fenetre(maintenant);
        let signature = self
            .cle
            .sign(&message_signe(contexte::PRESENCE, &(id, fenetre))?);
        CodePresence {
            seance: self.seance.clone(),
            jeton: JetonPresence {
                seance: id,
                fenetre,
                signature,
            },
        }
        .encoder()
    }

    /// Accepts a ballot if it is signed, for this session, during it, with a token whose
    /// window is not over (by this device's clock, + tolerance), and the first from this key.
    pub fn recevoir(&mut self, b: BulletinSeance, maintenant: u64) -> std::result::Result<(), RefusBulletin> {
        let c = &b.contenu;
        let s = &self.seance.contenu;
        if b.verifier().is_err() || c.choix as usize >= s.options.len() {
            return Err(RefusBulletin::Invalide);
        }
        if c.seance != self.seance.id() || c.jeton.verifier(&self.seance).is_err() {
            return Err(RefusBulletin::AutreSeance);
        }
        if maintenant < s.debut || maintenant > s.fin + SEANCE_TOLERANCE_MS {
            return Err(RefusBulletin::HorsSeance);
        }
        let pas = s.pas_s as u64 * 1000;
        let fin_fenetre = (c.jeton.fenetre + 1) * pas;
        if maintenant > fin_fenetre + SEANCE_TOLERANCE_MS || c.jeton.fenetre * pas > maintenant + SEANCE_TOLERANCE_MS {
            return Err(RefusBulletin::JetonPerime);
        }
        if self.bulletins.iter().any(|x| x.contenu.votant == c.votant) {
            return Err(RefusBulletin::DejaVote);
        }
        if self.bulletins.len() >= SEANCE_BULLETINS_MAX {
            return Err(RefusBulletin::Invalide);
        }
        self.bulletins.push(b);
        Ok(())
    }

    /// Ballots from keys outside the roll (none without a roll).
    pub fn hors_registre(&self) -> usize {
        match &self.registre {
            Some(r) => self.bulletins.iter().filter(|b| !r.contains(&b.contenu.votant)).count(),
            None => 0,
        }
    }

    /// Closes the session: counts, lists every ballot, records the headcount; signed.
    pub fn cloturer(&self, organisateur: &Identite, effectif: Option<u32>, maintenant: u64) -> Resultat<ResultatSeance> {
        if organisateur.cle_publique() != self.seance.contenu.organisateur {
            return Err(refus("seul l'organisateur clôt la séance"));
        }
        let mut voix = vec![0u32; self.seance.contenu.options.len()];
        let mut hors = 0;
        for b in &self.bulletins {
            let dans = self
                .registre
                .as_ref()
                .is_none_or(|r| r.contains(&b.contenu.votant));
            if dans {
                voix[b.contenu.choix as usize] += 1;
            } else {
                hors += 1;
            }
        }
        let mut bulletins: Vec<[u8; 32]> = self.bulletins.iter().map(empreinte_bulletin_seance).collect();
        bulletins.sort();
        let contenu = ContenuResultatSeance {
            seance: self.seance.id(),
            organisateur: organisateur.cle_publique(),
            cloture: maintenant,
            voix,
            bulletins,
            hors_registre: hors,
            effectif,
        };
        let signature = organisateur.signer_avec_contexte(contexte::RESULTAT_SEANCE, &contenu)?;
        Ok(ResultatSeance { contenu, signature })
    }
}

impl Compte {
    /// Reads a presence code scanned in the room (signatures checked, not the time: the
    /// session device decides).
    pub fn lire_presence(&self, code: &str) -> Resultat<CodePresence> {
        CodePresence::decoder(code)
    }

    /// Signs my ballot for an assembly, with the token I scanned. Once per session.
    pub fn voter_seance(&mut self, code: &CodePresence, choix: u8) -> Resultat<BulletinSeance> {
        let id = code.seance.id();
        if choix as usize >= code.seance.contenu.options.len() {
            return Err(refus("choix invalide"));
        }
        let cle = format!("{PREFIXE_MON_BULLETIN}{}", id.hex());
        if self.depot.reglage(&cle)?.is_some() {
            return Err(refus("vous avez déjà voté"));
        }
        let contenu = ContenuBulletinSeance {
            seance: id,
            votant: self.cle(),
            choix,
            horodatage: maintenant_ms(),
            jeton: code.jeton.clone(),
        };
        let signature = self.identite.signer_avec_contexte(contexte::BULLETIN_2, &contenu)?;
        let b = BulletinSeance { contenu, signature };
        self.depot.definir_reglage(&cle, Some(&postcard::to_stdvec(&b)?))?;
        Ok(b)
    }

    /// Is my ballot listed in the signed result? `None` if I did not vote in this session.
    pub fn mon_bulletin_compte(&self, seance: &Seance, resultat: &ResultatSeance) -> Resultat<Option<bool>> {
        resultat.verifier(seance)?;
        let Some(brut) = self
            .depot
            .reglage(&format!("{PREFIXE_MON_BULLETIN}{}", seance.id().hex()))?
        else {
            return Ok(None);
        };
        let b: BulletinSeance = postcard::from_bytes(&brut)?;
        Ok(Some(resultat.contenu.bulletins.contains(&empreinte_bulletin_seance(&b))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StockageMemoire;

    const DEBUT: u64 = 1_803_884_400_000;
    const MINUTE: u64 = 60_000;

    fn compte(nom: &str) -> Compte {
        Compte::creer(Box::new(StockageMemoire::nouveau()), nom, 46.52, 6.63).unwrap()
    }

    fn session(org: &Compte, registre: Option<Vec<CleAuteur>>) -> SessionAssemblee {
        SessionAssemblee::ouvrir(
            org.identite(),
            "Nouveau local pour le club ?",
            vec!["Oui".into(), "Non".into()],
            DEBUT,
            2 * 3600 * 1000,
            registre,
            None,
        )
        .unwrap()
    }

    #[test]
    fn presents_votent_une_fois_et_le_resultat_liste_leurs_bulletins() {
        let org = compte("Présidente");
        let mut s = session(&org, None);
        let code = s.code(DEBUT + 5 * MINUTE).unwrap();
        assert!(code.starts_with(PREFIXE_PRESENCE));
        let mut votants: Vec<Compte> = (0..3).map(|i| compte(&format!("Membre {i}"))).collect();
        for (i, v) in votants.iter_mut().enumerate() {
            let lu = v.lire_presence(&code).unwrap();
            let b = v.voter_seance(&lu, (i % 2) as u8).unwrap();
            assert_eq!(s.recevoir(b.clone(), DEBUT + 5 * MINUTE + 10_000), Ok(()));
            assert_eq!(s.recevoir(b, DEBUT + 5 * MINUTE + 11_000), Err(RefusBulletin::DejaVote));
            assert!(v.voter_seance(&lu, 0).is_err(), "once");
        }
        let r = s.cloturer(org.identite(), Some(3), DEBUT + 60 * MINUTE).unwrap();
        assert_eq!(r.contenu.voix, vec![2, 1]);
        assert_eq!(r.exces(), None);
        for v in &votants {
            assert_eq!(v.mon_bulletin_compte(&s.seance, &r).unwrap(), Some(true));
        }
        // A result that leaves a ballot out is detected by its voter.
        let mut tronque = r.contenu.clone();
        let omis = empreinte_bulletin_seance(&s.bulletins[0]);
        tronque.bulletins.retain(|e| *e != omis);
        let signature = org.identite().signer_avec_contexte(contexte::RESULTAT_SEANCE, &tronque).unwrap();
        let tronque = ResultatSeance { contenu: tronque, signature };
        let premier = votants
            .iter()
            .find(|v| v.cle() == s.bulletins[0].contenu.votant)
            .unwrap();
        assert_eq!(premier.mon_bulletin_compte(&s.seance, &tronque).unwrap(), Some(false));
        // A result signed by someone else is refused.
        let mut faux = r.clone();
        faux.contenu.voix = vec![0, 3];
        assert!(faux.verifier(&s.seance).is_err());
    }

    #[test]
    fn jeton_transfere_ou_en_retard_refuse() {
        let org = compte("Présidente");
        let mut s = session(&org, None);
        let code = s.code(DEBUT + 10 * MINUTE).unwrap();
        // A photo of the screen forwarded by chat, used 3 minutes later at home.
        let mut absent = compte("À la maison");
        let lu = absent.lire_presence(&code).unwrap();
        let b = absent.voter_seance(&lu, 0).unwrap();
        assert_eq!(s.recevoir(b, DEBUT + 13 * MINUTE), Err(RefusBulletin::JetonPerime));
        // Within the window + tolerance it passes.
        let mut present = compte("Dans la salle");
        let b = present.voter_seance(&present.lire_presence(&code).unwrap(), 1).unwrap();
        assert_eq!(s.recevoir(b, DEBUT + 10 * MINUTE + 75_000), Ok(()));
        // A token of another session, or a forged one, is refused.
        let autre = session(&org, None);
        let code_autre = autre.code(DEBUT + 10 * MINUTE).unwrap();
        let mut intrus = compte("Intrus");
        let mut lu = intrus.lire_presence(&code_autre).unwrap();
        lu.seance = s.seance.clone();
        let b = intrus.voter_seance(&lu, 0).unwrap();
        assert_eq!(s.recevoir(b, DEBUT + 10 * MINUTE + 1000), Err(RefusBulletin::AutreSeance));
        // After the session: refused.
        let code_fin = s.code(DEBUT + 2 * 3600 * 1000 - 1000).unwrap();
        let mut tard = compte("Tard");
        let b = tard.voter_seance(&tard.lire_presence(&code_fin).unwrap(), 0).unwrap();
        assert_eq!(s.recevoir(b, DEBUT + 3 * 3600 * 1000), Err(RefusBulletin::HorsSeance));
        // A tampered code does not even decode.
        let mut corrompu: Vec<char> = code.chars().collect();
        let milieu = corrompu.len() / 2;
        corrompu[milieu] = if corrompu[milieu] == 'A' { 'B' } else { 'A' };
        let corrompu: String = corrompu.into_iter().collect();
        assert!(CodePresence::decoder(&corrompu).is_err());
    }

    #[test]
    fn effectif_et_registre_contre_les_fermes_de_cles() {
        let org = compte("Présidente");
        let membres: Vec<Compte> = (0..3).map(|i| compte(&format!("Membre {i}"))).collect();
        let registre: Vec<CleAuteur> = membres.iter().map(|m| m.cle()).collect();
        let mut s = session(&org, Some(registre.clone()));
        assert_eq!(s.seance.contenu.registre, Some(empreinte_registre(&registre)));
        let t = DEBUT + 20 * MINUTE;
        let code = s.code(t).unwrap();
        for mut m in membres {
            let b = m.voter_seance(&m.lire_presence(&code).unwrap(), 0).unwrap();
            s.recevoir(b, t + 1000).unwrap();
        }
        // Five fresh keys relayed live from outside vote "no".
        for i in 0..5 {
            let mut f = compte(&format!("Clé {i}"));
            let b = f.voter_seance(&f.lire_presence(&code).unwrap(), 1).unwrap();
            s.recevoir(b, t + 2000).unwrap();
        }
        let r = s.cloturer(org.identite(), Some(4), t + MINUTE).unwrap();
        assert_eq!(r.contenu.voix, vec![3, 0], "outside the roll: not counted");
        assert_eq!(r.contenu.hors_registre, 5);
        assert_eq!(r.contenu.bulletins.len(), 8);
        assert_eq!(r.exces(), Some(4), "8 ballots, 4 people counted");
        assert!(s.cloturer(compte("Autre").identite(), None, t).is_err());
    }
}
