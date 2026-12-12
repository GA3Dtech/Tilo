# Tilo threat model

Status: draft for the security work before the public beta (brief of 2026-12-11, lots P0–P2).
Baseline: 0.6 on `main` (personal node, signed device list, linked computer). Statuses below:
**done** (on `main`), **in progress** (lot being implemented), **planned** (lot id, design in
`docs/design/` where marked *[decision]*), **open** (no lot yet). Update this file in the same
commit as any change that moves a line.

## 1. Assets

| Asset | Where it lives | Why it matters |
|---|---|---|
| Account secret key (ed25519) | phone, **personal node** (same key), backup file | Whoever holds it *is* the person: signs posts, sponsorships, ballots, verdicts |
| Trust graph: "met in person", sponsorships | contacts table, invitations, sync responses | Everything in Tilo (score, tiers, juries) is derived from it |
| Score, tier, sanctions | local score on the person's own device (display only); the tier that grants anything is computed by each receiver from evidence bundles and jury decisions (P0-5) | Gates articles, votations, discussions, showcase size |
| Posts, messages, ballots | SQLite in clear on phone and node; posts also on community relays | Private speech; votation outcomes |
| Exact position | settings, sent to chosen family | Physical safety |
| Network address (Iroh ticket, may contain IPs) | invitations (QR), device list, linked-computer QR | Lets someone reach or locate a device |
| Session keys of linked computers | phone settings, browser memory | Remote control of the account |

## 2. Trust boundaries

1. **Human ↔ device**: what a QR code or a screen claims vs who is really in front of you.
2. **My device ↔ my contacts' devices** (sync): everything received is untrusted until verified.
3. **My phone ↔ my personal node**: same key, so the node is inside my trust boundary; a node
   at home is physically less protected than a phone in a pocket.
4. **My phone ↔ a linked computer**: the browser only holds a session key; the phone executes.
5. **Devices ↔ helpers** (community relay, Iroh relays and discovery): may store or see traffic,
   never trusted with plaintext or decisions.
6. **Core ↔ the device it runs on**: a modified client controls its own core. Rules that matter
   to *others* must therefore be enforced by the receiver (P0-5), never only by the sender.

## 3. Adversaries

| # | Adversary | Wants | Can do today (0.6) | Mitigation (status) | Residual risk |
|---|---|---|---|---|---|
| A1 | **Fake-account maker** (one person, many keys or phones) | Climb tiers fast, look trustworthy, weigh on votes and juries (place questions, assemblies) | Generate keys at will; sponsor non-contacts (+10 each, P0-1 bug); be sponsored by throwaway keys (+5 each); a screenshot of an `inv1` QR creates a "met in person" contact remotely | Sponsor only a met contact (P0-1, done); capped and diminishing sponsorship points (P0-2, done); domain-separated signatures (P0-3, done); twice-signed `Rencontre` with a 10-minute QR, 4-digit SAS, sponsorships carrying the meeting (P0-4, done); tier observed by receivers from anchored evidence (P0-5, done); place questions show the share of known voters, assemblies need a presence token valid ~90 s, a headcount and an optional members' roll (done, core) | One person with several phones can still "meet" themselves; their tier stays low for observers who are not part of the ring (P0-5 anchoring). Slow, patient sybils (months of real activity) are not stopped, only slowed |
| A2 | **Modified client** | Bypass quotas, tiers, blocks, sanctions; withhold ballots | Score, quotas and blocks are local settings; `sanctionner` is called by the client itself; moderation exists only in the simulation; a votation author can drop ballots | Receiver-side check of advanced publications (observed tier, weekly quota, future dates) and of observed blocks, refusals counted and told to the author (P0-5, done); signed result with ballot hashes, voter inclusion check, audience check (P1-2, done); sanctions are signed jury `Decision`s that every receiver verifies and applies (P1-1, done) | Quotas are only checked on what each receiver sees: an author can split publications over disjoint audiences. A client can always lie about its own local UI state. An isolated receiver may miss a decision for a while |
| A3 | **Colluding group** | Escape moderation, rig a votation | Reports are judged by the author's sponsors, often accomplices (simulation: 61 % of abuse unpunished when half the sponsors collude) | Random jury drawn verifiably at 2 hops (3 when too few), excluding the author's met contacts, its sponsorship circle and the reporter's sponsors and sponsees; reports hide a post for the reporter only; sealed mail along signed meetings; omission check and author's contestation (P1-1, done); ballots only from the declared audience (P1-2) | A group that controls most of the author's 2-hop neighbourhood still controls the jury; small isolated communities may not have enough eligible jurors (then nobody is sanctioned); a modified juror client can reveal the reporter's key; the clerk may set aside up to 4 keys below the cut-off without naming them |
| A4 | **Malicious contact** | Flood, track, harass | Send unbounded sync responses (only posts are capped, at 200), unchecked media at reception, many messages; receive an exact position that never expires | Per-response limits on posts, ballots, messages and bytes; media checked at reception with decoding limits (P2, done); exact-position sharing expires after 30 days, visible list "who sees my exact position", silent withdrawal (P1-6, done); hide / restrict (done) | A contact who is family by choice can still use a valid position share during its validity; harassment by a real contact is a social problem: restrict + remove contact |
| A5 | **Curious or compromised community relay** | Read or sell content | Hosted posts (`Hebergement`) are stored in clear; relays see who fetches whom | Per-post keys sent in the per-recipient manifest, relay stores ciphertext only (P1-3, planned); **no commune hosts a relay before P1-3**. Community mailboxes for Tilo points (done) carry only sealed envelopes (authenticated visible part, proof of work, per-point caps, 7 days) and public point payloads, and hand envelopes only on a fresh signed collection proof; direct messages between contacts never go through them | Metadata (who is hosted, fetch times, sizes; for mailboxes: recipient key, point, size, timing) remains visible to the relay |
| A6 | **Phone thief or seizure** | Read messages and posts, impersonate | SQLite not encrypted, messages in clear; key readable from the store; backup brute-forceable offline with default Argon2 parameters | SQLCipher + messages encrypted at rest (P1-3); explicit Argon2 parameters in the backup header, strong passphrase (P1-5, done); OS lock screen (done by the OS) | An unlocked phone in the attacker's hand is the person. No remote revocation of a key yet (needs per-device sub-keys) |
| A7 | **Fake QR** (sticker over a real one, hostile screen) | Get an impostor added; link a hostile computer; steal the account via a fake personal-node code | `inv1` invitations are unsigned and undated; the scanner sees a self-declared name only. A `lien1` link QR shown by a hostile computer is accepted after a 6-digit fingerprint that the attacker's own screen displays. **A fake personal-node QR receives the account secret key** (`MessagePerso::Appairage`) | Signed ephemeral invitation, "who signed this and since when" screen before any action, short authentication string compared on both screens (P0-4/P1-4, done); online invitations `inv2` are signed, dated (≤ 30 days) and create online contacts only, unsigned `inv1` refused (P1-4, done); public QRs never carry a personal address (P1-4, done: Tilo points refuse invitations, IP literals, compact addresses and tickets; replies to points are sealed envelopes and open only a limited, expiring passage contact labelled as a stranger); linked computer: full rights at most 7 days, read-only 30 days (done); read-only by default in the future linking screen (P2); node pairing: a 6-digit verification code printed by the node and shown by the phone must match before the key is sent (done); then per-device sub-keys so a node never receives the main key (P2) | A person who confirms without reading is still fooled; physical presence does not prove good intent |
| A8 | **Stolen or compromised personal node** (Raspberry Pi at home) | Same as A6, for months without the owner noticing | The node holds the phone's secret key and a full copy of contacts, messages and settings, in clear | Encryption at rest (P1-3); per-device sub-keys, revocable by the phone through the signed device list (P2, roadmap §8 item 8) | Until sub-keys exist, a stolen node is a stolen identity: the only remedy is a new account |
| A9 | **Hostile linked computer or compromised browser** | Act as the person, read the feed | Full rights for up to 30 days if the user chose "full"; orders are signed, counted and executed by the phone; sponsoring and device management are reserved to the phone | Read-only by default, shorter maximum duration, large fingerprint on both screens (P2); revocation from the phone (done) | Whatever the browser can display, malware on the computer can read |
| A10 | **Network observer, Iroh relays and discovery** | Learn who talks to whom, locate people | Iroh traffic is end-to-end encrypted (done); relays and discovery see endpoint ids, IPs and timing; invitations and device lists carry addresses | Short-lived personal QR, blanked after 10 minutes (P1-4, done); no address in public QRs (P1-4, rule); relay-only addresses where possible (open) | Traffic analysis by Iroh relay operators; IP exposure to contacts with whom one syncs directly |
| A11 | **Coercive partner or family member** | Control and track | Exact position shared with no expiry; withdrawal is visible on the next sync; phone inspection | Position expiry and reconfirmation, visible list, silent withdrawal (P1-6) | A coerced person can be forced to reconfirm; Tilo cannot fix physical coercion, only avoid making it easier |
| A12 | **Supply chain** (dependency, build machine) | Backdoor every device | No `cargo audit` / `cargo deny`, no CI | `cargo audit` + `cargo deny` in CI, `SECURITY.md` with a contact address (P2); fuzzing of decoders (P2) | Trust in the Rust and Flutter toolchains and in the Iroh crates |

## 4. Cross-cutting rules (apply to every new feature)

- **The receiver decides.** Anything that grants a power over others (tier, quota, sanction,
  ballot, decision) must be verifiable by the receiving device from signed evidence.
- **One signing function with a versioned context** (P0-3). New signed structures add a context
  (`tilo/<kind>/<version>`) and a test that the signature fails under every other context.
- **Every input from a peer is bounded** (count and bytes, constants in `limites.rs`) and fuzzed.
- **No personal network address in anything that may be shown in public.**
- **Before any action triggered by a QR code, show who signed it and since when.**
- No central server, no mandatory certificate authority, no official ID checks (brief §3).

## 5. Out of scope for this model

Compromised operating systems, hardware attacks, legal compulsion of a person, and attacks on
people outside Tilo (social engineering by phone, etc.).
