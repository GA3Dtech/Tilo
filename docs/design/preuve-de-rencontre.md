# Design: proof of meeting (P0-4) and what a QR code may contain (P1-4)

Status: **validated by the owner (2026-12-12, all recommendations) and implemented in 0.7**:
core `noyau/src/rencontre.rs`, protocol `noeud/src/rencontre.rs` (`tilo/rencontre/0`), app
`app/lib/ecrans/rencontre.dart`. Builds on P0-1/P0-2 (sponsor only a met contact, capped points)
and P0-3 (`signer_avec_contexte`, versioned contexts).

Implementation notes (where the code differs from or details the text below):
- The `Parrainage` carries the whole `Rencontre` (not only its id), so that every receiver can
  check it without asking anyone; the content still signs the id. The meeting may be dated up to
  `ECART_HORLOGE_RENCONTRE_MS` after the sponsorship (two clocks).
- `rencontre_en_vrai` stays stored: it marks contacts "met" before 0.7 (`Contact::a_confirmer`);
  only `Contact::rencontre` counts (`rencontre_prouvee`). New contacts are online until a meeting
  is signed.
- The summary exchanged over Iroh is the other's sponsorships; the "known since" date is the
  oldest meeting carried by a sponsorship from one of my met contacts.
- Without network, the scanner adds the other as an online contact when it shows `rdm1`, so that
  the next sync can bring back the countersigned meeting.
- Not done: fuzz targets for the decoders (P2; a no-panic test on random bytes stands in), public
  `pub1` QR codes (nothing public uses a QR code yet).

## Problem

`ajouter_contact` accepts any `inv1…` string: a screenshot sent by chat creates a contact
"met in person". The invitation is neither signed, dated nor single-use, the name is
self-declared, and it carries the owner's network address. All of Tilo's trust rests on
"met in person", so it must become a **fact signed by both people, at the same moment**.

## Structures (new module `noyau/src/rencontre.rs`)

```rust
/// Shown as a QR code (prefix `rdv1`), valid INVITATION_EPHEMERE_MS (limites.rs: 10 min).
pub struct ContenuInvitationEphemere {
    pub cle: CleAuteur, pub nom: String, pub zone: String,
    pub nonce: [u8; 16], pub emise_le: u64,
    pub adresse_reseau: Option<String>,   // Iroh address, so the scanner can answer at once
}
pub struct InvitationEphemere { contenu, signature }      // context "tilo/invitation/1"

pub struct ContenuRencontre {
    pub a: CleAuteur, pub b: CleAuteur,                    // a = the one who showed the QR
    pub nonce_a: [u8; 16], pub nonce_b: [u8; 16],
    pub horodatage: u64,                                   // b's clock, checked by a (±10 min)
}
pub struct Rencontre { contenu: ContenuRencontre, signature_a: Signature, signature_b: Signature }
// both sign the same bytes under context "tilo/rencontre/1"; id = blake3(postcard(contenu))
```

`Contact` gains `rencontre: Option<Rencontre>`; `rencontre_en_vrai` becomes "has a valid
`Rencontre` with me" (kept as a field for storage, recomputed on load). `ContenuParrainage`
gains `rencontre: [u8; 32]` (id of the sponsor–sponsee `Rencontre`), context
`"tilo/parrainage/2"`; a sponsorship is valid only together with that `Rencontre`, whose keys
are the sponsor and the sponsee and whose date precedes the sponsorship. `Compte::parrainer`
refuses a contact without a `Rencontre` (replaces the P0-1 check).

## Handshake (both phones online, the normal case: one scan)

1. **A** taps *Meet* → shows `rdv1…`. A remembers the nonce until expiry.
2. **B** scans. B's core checks signature, `|now − emise_le| ≤ 10 min`, not its own key.
3. B connects to A's address (new ALPN `tilo/rencontre/0`, accepts non-contacts, rate-limited)
   and sends `nonce_a`, its own signed ephemeral invitation (`nonce_b`). Each side returns a
   **summary**: name, key fingerprint, "known since" and sponsors (below).
4. Both screens show the other person and the same **short authentication string** (SAS):
   4 digits from `blake3("tilo/sas/1" ‖ a ‖ b ‖ nonce_a ‖ nonce_b)`. They check the digits match
   and tap *Confirm*.
5. B signs `ContenuRencontre` and sends it; A checks `nonce_a` is its own, unexpired, not yet used
   with B, `horodatage` close to its clock, then countersigns and returns the `Rencontre`.
   Both store it; the contact is "met". Each nonce may complete with up to
   `RENCONTRES_PAR_INVITATION` (10) different people (a table at an association meeting).

**Fallback without network (QR both ways, two scans):** B shows `rdm1…` = its signed half
(`ContenuRencontre` + `signature_b` + B's ephemeral invitation); A scans, checks, countersigns.
A is complete at once; B receives the complete `Rencontre` in A's first sync response
(`Reponse::Contenu.rencontres`, see score-verifiable.md). Until then B shows "meeting pending".
The SAS is shown on both screens here too.

No central server: the only channels are the screen, the camera and a direct Iroh connection.

## Long-lived invitations and public QR codes

- **Online invitation** `inv2…`: signed (`"tilo/invitation-durable/1"`), dated, valid up to
  30 days, may be sent by chat. It creates a contact **"online" only** (`rencontre: None`),
  never "met". It may carry an address because it is given privately.
- **Public QR** `pub1…` (places, shops, objects, votations on the square, later): points to a
  **signed object** (showcase, votation) by author key + id, plus at most a community relay or
  topic address. **Never a personal network address**, never an invitation.
- **Personal invitation** `rdv1…`: never printed; the app shows it only on demand and blanks it
  after 10 minutes (no screenshot value after that).

## "Who signed this and since when" (before any action)

Every scanned Tilo code first opens a confirmation screen, before anything is stored or sent:
name, zone, key fingerprint (same 6-digit format as the linked-computer fingerprint), and what
the scanner can verify itself: already a contact / sponsored by *your contact X* / "known since
<month>" = date of the oldest `Rencontre` countersigned by one of your met contacts (P0-5
anchoring) / otherwise **"New to you: nobody you know has met this account"**. For `lien1`
(linked computer) and the personal-node code, the same screen shows the device fingerprint,
which must also be displayed large on the computer / the Pi.

## Migration

Existing "met" contacts have no `Rencontre`. They are shown as **"met (before 0.7, to
confirm)"**: kept in groups and feeds, but they cannot be sponsored and do not count as evidence
until a handshake is done at the next meeting (one tap: *Confirm our meeting*). Existing
sponsorships stay displayed but are not counted (P0-2/P0-5). `CHANGELOG.md`: incompatible
change (invitation, sponsorship, contact storage; DB version bump).

## Residual attacks

- **One person, several phones**: can meet themselves. Cost becomes physical (one phone per
  key, in hand); P0-2 caps the points and P0-5 gives such rings little weight for outsiders.
- **Accomplice at a distance during the 10 minutes** (screenshot relayed live): defeated by the
  SAS only if A really compares the digits; the confirmation names who is joining.
- **Clock lies**: `horodatage` is only as honest as the two signers; outsiders cannot check it.
- **Coerced meeting**: a signature proves presence, not consent or good faith.

## Tests to write

Core (`rencontre.rs`, `compte.rs`): expired invitation refused; reused nonce with the same B
refused; 11th person on one nonce refused; tampered field fails each signature; a `Rencontre`
signature does not verify under `tilo/parrainage/2` or `tilo/post/1` (P0-3 style); `inv2`
creates an online contact; sponsoring without a `Rencontre` refused; sponsorship with a
`Rencontre` between other keys rejected on reception; migrated contact cannot sponsor until
confirmed. Simulation: two-scan fallback completes after one sync. `noeud/tests`: the one-scan
handshake end to end over Iroh. Fuzz targets for the three decoders (P2).

## UX steps in the app (Network tab)

*Meet someone* → my QR (10-min ring countdown) or *Scan* → confirmation screen (name,
fingerprint, known since, sponsors) → both see 4 digits → *They match* → "You met Alice ✓"
→ file in a group. Offline: *No network? Show my code instead* → second scan. Contact card:
"met on 12 Dec 2026" or "online contact — meet to confirm". Strings in all six languages.

## Decisions for the owner

1. Invitation validity: **10 minutes** (brief says 5–10). Recommendation: 10, groups need time.
2. One QR usable by several people (up to 10, each once) vs single-use. Recommendation: up to 10, with SAS.
3. Add the 4-digit SAS comparison on both screens. Recommendation: yes; it is the only defence against a live-relayed screenshot.
4. Default flow: one scan + Iroh, with two-scan fallback offline. Recommendation: yes.
5. Existing "met" contacts: no grace period, re-confirm at next meeting. Recommendation: yes (few users today).
6. Long-lived invitations (`inv2`, ≤ 30 days) create online contacts only and may carry an address. Recommendation: yes.
7. Public QR codes (`pub1`) carry no personal network address, only a signed object reference. Recommendation: yes, rule recorded in §9.

## Implementation plan (commits, after validation and after P0-3 lands)

1. Core: `InvitationEphemere`, `Rencontre`, contexts, limits in `limites.rs`, unit tests.
2. Core: `Contact.rencontre`, `rdv1`/`rdm1`/`inv2` codecs, `Compte::commencer_rencontre`,
   `repondre_rencontre`, `conclure_rencontre`; migration flag; DB version bump.
3. Core: `ContenuParrainage.rencontre` (`tilo/parrainage/2`), sponsoring requires a `Rencontre`;
   CHANGELOG incompatibility note; decision log line.
4. Simulation + demo: meetings through the handshake; guided tour updated; `demo-web/dist` rebuilt.
5. `noeud`: ALPN `tilo/rencontre/0` (rate-limited), end-to-end test.
6. Bridge + Flutter: meet / scan / SAS / confirmation screens, six languages; bridge regenerated.
7. Docs: THREAT_MODEL statuses, CONCEPT §1 ("added face to face" now means a signed meeting).
