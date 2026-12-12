# Tilo points — design

Status: **validated by the owner (2026-12-12), all 13 decisions as recommended; partly
implemented** (see "Implementation status" at the end). Source: the owner's adoption brainstorm (situations that make
Tilo worth installing), the security brief (P0-3 signature contexts, P0-4 ephemeral invitations,
P0-5 receiver-side verification, P1-2 votation integrity, P1-4 what a QR holds), and the code as
of 0.6 (`noyau/src/canaux.rs`, `identite.rs`, `post.rs`, `publications.rs`, `limites.rs`,
`score.rs`, `synchro.rs`, `appareils.rs`, `noeud/src/lib.rs`).

Companion document: [`docs/ADOPTION.md`](../ADOPTION.md) (phases, field tests, printed material).

---

## 1. The idea in five lines

A **Tilo point** is a small, **signed, public object attached to a place or a thing**: a listing
on a bike for sale, a shop window, a question on a poster, an article flyer, the channel of a
building hall or a mountain hut. It is printed as a QR code. Scanning it shows **who signed it and
since when, before anything else**; the first useful action (contact the seller, vote, read,
"I saw the cat") needs no contacts; installing the app *lands you on the point*, already
following its place. A point **never contains a person's network address**.

## 2. What already exists and what is new

| Exists (0.6) | Reused for points |
|---|---|
| `Post`, `ContenuPost`, `Audience`, `Genre` (post, discussion, article, votation) | Content that flows *inside* a point's channel is ordinary posts |
| `Canal::{Sujet, Quartier}`, `integrer_canal` (only sponsored authors are accepted) | A new `Canal::Point(IdPoint)`: following a point = following a channel |
| `Invitation` (`inv1…`, carries `adresse_reseau`) | **Not** used for public QR codes (P1-4). Stays the personal, face-to-face path (made ephemeral by P0-4) |
| `Parrainage` (signed sponsorship) | Shown on the signer card ("sponsored by …") |
| `Bulletin`, `Resultats` (votations) | Reused for place questions and assemblies, with a presence token |
| `MessageDirect` | Reused after a passage contact exists |
| `limites.rs`, `score.rs` (`Palier`, weekly quotas) | New point quotas and tier gates |
| `Hebergement` (community relay, temporary hosting) | The community relay gains an optional **mailbox** role |
| `media.rs` (re-encoding strips EXIF/GPS) | Point photos go through the same pipeline |

New: `noyau/src/points.rs` (data model, encoding, verification, quotas), `noyau/src/passage.rs`
(passage contacts), `noyau/src/institution.rs` (`.well-known/tilo.json` verification, network
free), `noyau/src/seance.rs` (assembly presence tokens), a small static web viewer, and a
mailbox service in `noeud`.

## 3. Data model

All signatures use the domain-separated helper from P0-3
(`signer_avec_contexte(contexte, contenu)` / `verifier_avec_contexte`). Contexts introduced here:

| Context | Signed structure | Signed by |
|---|---|---|
| `"tilo/point/1"` | `ContenuPoint` | point author |
| `"tilo/point-retrait/1"` | `ContenuRetrait` (withdraw / mark sold / found) | point author |
| `"tilo/point-retour/1"` | `ContenuRetour` (reply from a scanner) | scanner |
| `"tilo/seance/1"` | `ContenuSeance` (assembly session) | organiser |
| `"tilo/presence/1"` | presence token (seance id + window) | ephemeral session key |
| `"tilo/bulletin/2"` | `ContenuBulletin` + optional presence token | voter |
| `"tilo/resultat/1"` | `ContenuResultat` (closing result with ballot hashes, P1-2) | votation author |

### 3.1 The point

```rust
/// 16 bytes: blake3(postcard(auteur, numero))[..16]. Stable across new versions of the point.
pub struct IdPoint(pub [u8; 16]);

pub struct ContenuPoint {
    pub version: u8,                 // format version, starts at 1
    pub auteur: CleAuteur,
    pub numero: u64,                 // author-local counter: id = hash(auteur, numero)
    pub revision: u32,               // 0, 1, 2… a new revision replaces the previous one
    pub horodatage: u64,             // signing time (ms)
    pub expire_le: u64,              // hard expiry, bounded per kind (section 5)
    pub nom_auteur: String,          // display name as signed (≤ 60 chars)
    pub zone: String,                // 5 km geohash of the PLACE (not of the author's home)
    pub langue: Langue,
    pub titre: String,               // ≤ 80 chars
    pub texte: String,               // ≤ 280 chars (it must fit in a QR, section 4)
    pub genre: GenrePoint,
    pub media: Option<RefMedia>,     // photo by reference only, never inline
    pub domaine: Option<String>,     // claimed institution domain, checked via .well-known (§9)
    pub boites: Vec<String>,         // ≤ 2 mailbox hints: community relays only (§7)
    pub miroir: Option<String>,      // https URL of a static signed copy (verified domains only)
}

pub enum GenrePoint {
    /// Object for sale / to give / to lend (library of things). 7 days.
    Annonce { prix_centimes: Option<u32>, don: bool, pret: bool },
    /// Lost or found animal or object. 14 days, ends when marked found.
    Recherche { quoi: Recherche, trouve: bool },        // Animal | Objet, Perdu | Trouve
    /// A shop window: a channel of short updates (opening hours, arrivals, evening unsold goods).
    Vitrine { horaires: Option<String> },
    /// A place channel: building hall, trail/hut, book box, public pillar, event, club…
    Lieu { lieu: GenreLieu, ferme: bool },             // ferme = members only (§6.3)
    /// A consultative question on a place (poster, stall). Always shown as consultative.
    Question { options: Vec<String>, cloture: u64 },
    /// A question asked in an assembly: votes need a presence token (§10).
    Assemblee { options: Vec<String>, seance: IdSeance },
    /// An article flyer: summary inline, body fetched (30 days).
    Article { empreinte_corps: [u8; 32], taille_corps: u32 },
}

pub enum GenreLieu { Immeuble, Sentier, Cabane, BoiteALivres, Pilier, Evenement, Club, Autre }

pub struct RefMedia { pub empreinte: [u8; 32], pub octets: u32, pub largeur: u16, pub hauteur: u16 }

pub struct Point { pub contenu: ContenuPoint, pub signature: Signature }

/// What a QR code holds: the point plus at most two sponsorships of its author,
/// so a scanner who knows a sponsor sees "sponsored by Marie" without any network.
pub struct PointPartage { pub point: Point, pub parrainages: Vec<Parrainage> } // ≤ 2
```

Rules checked by `Point::verifier()` (core, no network): valid signature under
`"tilo/point/1"`; `expire_le - horodatage` within the bound of its kind; text and title lengths;
`zone` is a valid 5 km geohash; `boites` and `miroir` are `https://`/relay hints that **cannot
parse as a personal Iroh ticket or an IP literal** (the encoder refuses them, the decoder drops
them); `miroir` only allowed with `domaine`; options 2–5 for questions.

### 3.2 Withdrawal and revisions

```rust
pub struct ContenuRetrait { pub point: IdPoint, pub auteur: CleAuteur, pub horodatage: u64,
                            pub motif: Retrait }            // Vendu | Trouve | Retire
```

A revision (`revision + 1`, same `numero`) replaces the previous one everywhere it is known; a
withdrawal ends it early. Both travel in the point's channel (§6) and, for a scanner, arrive with
the first fetch. A printed QR is therefore a **snapshot**: the viewer always prints
"as signed on <date>; may have been updated" and the app prefers the newest revision it knows.

### 3.3 Replies from scanners

Everything a stranger sends back to a point author is one structure:

```rust
pub struct ContenuRetour {
    pub point: IdPoint,
    pub auteur_point: CleAuteur,
    pub de: CleAuteur,
    pub nom: String,
    pub horodatage: u64,
    pub genre: GenreRetour,  // Contact { texte } | Vu { texte, zone } | Bulletin(Bulletin)
}
pub struct Retour { pub contenu: ContenuRetour, pub signature: Signature }

/// Sealed for the point author: X25519 derived from the author's ed25519 key,
/// ChaCha20-Poly1305 (already a dependency for backups). Carriers see only `pour`, `point`, size.
pub struct Enveloppe { pub pour: CleAuteur, pub point: IdPoint, pub expire_le: u64,
                       pub travail: u64, pub chiffre: Vec<u8> }
```

`travail` is a small proof of work (about one second on a phone) required only by community
mailboxes (§7), so that freshly generated keys cannot flood them.

## 4. What the QR holds

### 4.1 Format

A Tilo QR is always an **https URL**, so that any phone camera opens it:

```
https://<tilo-domain>/p#pt1.<base64url(deflate(postcard(PointPartage)))>
```

- The payload is in the **fragment** (`#…`): browsers never send it to the web server. The
  server only serves static files and learns nothing about which point was scanned.
- The Tilo app recognises the `#pt1.` payload **whatever the host**, so the QR keeps working in
  the app even if the domain disappears or someone hosts the viewer elsewhere.
- `pt1` = inline point. `pr1` = reference (below). `pz1` = assembly (point + presence token).
  These prefixes never overlap `inv1` (personal invitation), `par1` (sponsorship) or
  `tilo-noeud1.` (node pairing): one scanner, explicit kinds, no ambiguity (P1-4).
- Compression: raw deflate (`miniz_oxide`, pure Rust, compiles to WASM).

### 4.2 Inline by default

Rough sizes (postcard + deflate + base64url): key 32 B + signature 64 B + header ~40 B + title
and 280 characters of text ~200–300 B → **about 450–600 characters** of URL for a listing or a
lost cat, plus ~200 per sponsorship. That is a QR of version 12–17 at error-correction level M,
which scans reliably from a 6 cm sticker at arm's length and from an A5 poster at 1.5 m.

| Print size | Budget (payload chars) | What fits |
|---|---|---|
| Sticker (≥ 5 cm) | ≤ 450 | point without sponsorships, short text |
| A6 / table tent | ≤ 800 | point + 1 sponsorship |
| A5 / A4 poster | ≤ 1 200 | point + 2 sponsorships, 5 options |
| Screen (assembly) | ≤ 800, re-rendered every 30 s | question + presence token |

The encoder picks the richest variant that fits the chosen print size and tells the author what
was dropped. **Inline points need no network at all**: scanning one contacts nobody, so it can
never be used to track scanners and it works in a cellar, on a trail or at a fete with no signal.

### 4.3 Reference mode (only when it does not fit)

For an article body, a photo, or a living channel, the QR still holds the inline point (title,
summary, signer), and the rest is **fetched by id**. Fetch order, never through a personal
address:

1. **My own store** (already received).
2. **My contacts**, during the normal sync: a new optional field in `Demande` lists up to 8
   wanted ids (`veut: Vec<IdPoint / empreinte média>`); a contact who has them answers in
   `Reponse`. Contacts already see each other's addresses, nothing new is exposed.
3. **The point's channel room** (iroh-gossip, §6), once the real network for channels exists.
4. **The point's `miroir`** (static https copy, verified domains only): the bytes are signed, so
   the host is not trusted; the scanner's IP is seen by that institution's web server, like any
   visit to its website.
5. **A mailbox listed in `boites`** (community relay), which can also serve public point
   payloads and their media for the point's lifetime.

The author's personal node or phone is **never** listed in a QR. Whether a personal node may
serve its owner's points to strangers through a relay-only Iroh path is an open question (see
Decision 4): it needs a spike proving that Iroh never reveals the node's direct addresses to the
peer.

## 5. Lifetimes

New limits in `limites.rs` (names indicative):

| Kind | Point lifetime | Content inside | After the end |
|---|---|---|---|
| `Annonce` | 7 days (`DUREE_VIE_ANNONCE_MS`), renewable twice (each renewal counts in the quota) | — | gone everywhere |
| `Recherche` | 14 days, renewable once | "seen" replies 7 days | gone; "found" ends it at once |
| `Vitrine` | up to 365 days, re-signed silently by an active author | posts 7 days | descriptor gone if not re-signed |
| `Lieu` (hall, trail, book box, pillar, club) | up to 365 days, re-signed | posts 7 days (the trail's freshness is the point) | same |
| `Lieu::Evenement` | event end + 7 days | posts 7 days | gone |
| `Question` | closing 1–14 days (`VOTATION_DUREE_*`) | ballots | result kept 30 days after closing |
| `Assemblee` | session (10 min – 12 h) | ballots | result kept 30 days |
| `Article` | 30 days (`DUREE_VIE_ARTICLE_MS`) | — | gone unless in the showcase |
| Passage contact | 30 days from creation, unless met in person | messages follow DM rules | erased both sides |
| Presence token | 30 s window, accepted until window end + 60 s | — | — |

Showcase rule unchanged: an author may keep an article or a past listing in their showcase, but
the printed point itself still expires (an expired QR shows "expired on <date>").

## 6. Points as channels: "installing means arriving somewhere"

### 6.1 Following a point

`Canal` gains `Point(IdPoint)`. Scanning a point and installing the app **auto-follows** it
(the person can unfollow; the app says so on first launch). Content in a point channel is ordinary
`Post`s with `Audience { points: vec![id], .. }` (new audience field, like `sujets`), accepted by
`integrer_canal` with the same rules as topics: author signature, sponsored author, not hidden.
Only the **point author and the authors it admits** post in a `Vitrine`; anyone sponsored who
follows may post in an open `Lieu` (trail conditions, book box arrivals); a closed `Lieu` (§6.3)
admits members only.

### 6.2 First launch from a point

1. The QR opens the web viewer (app not installed) or the app (installed, Android App Link).
2. "Get Tilo" → store. After install, the app asks the person to **scan the poster again**
   (the poster is in front of them); as a fallback the viewer offers "copy the code", and the app
   checks the clipboard once, with consent, on first launch. No Play install referrer (it would
   tell Google which point each person installed from; see Decision 7).
3. Account creation stays 30 seconds: a name, the 5 km zone, no e-mail, no password.
4. The app opens **on the point**, already followed; the feed shows the point's channel, the
   author's showcase (the shop on the street) and, if the person accepts the pre-ticked toggle,
   the neighbourhood channel at 5 km. The first screen is never empty.
5. The first action (contact, vote, "I saw it") is one tap away.

### 6.3 Closed places (building hall, club, care home, crèche)

A closed `Lieu` is a channel whose posts carry a **member list signed by the point author**
(the hall's initiator). Joining needs a face-to-face step: the initiator (or any member allowed
to admit) scans the newcomer's ephemeral invitation (P0-4) in the hall. The QR in the lift then
only tells non-members "this is the hall of Rue X 12, ask a neighbour to add you". Photos of
children or residents (crèche, care home) are **only** allowed in closed places and are never
inline.

## 7. The passage contact

A weak link created when a scanner acts on a point (contact the seller, answer a lost-pet poster,
reply to a shop). It keeps the "met in person" trust model intact.

```rust
pub struct ContactPassage {
    pub cle: CleAuteur, pub nom: String,
    pub point: IdPoint,            // what we are talking about
    pub cree_le: u64, pub expire_le: u64,        // + 30 days (PASSAGE_DUREE_MS)
    pub envoyes: u16, pub recus: u16,            // per rolling 7 days
}
// compte.rs: Lien::Passage { point: IdPoint }
```

Rules (receiver-enforced on both sides):

- **Limited messages**: `PASSAGE_MESSAGES_SEMAINE = 10` each way, text only, 500 characters,
  no media, no links made clickable.
- **No relay, no feed**: a passage contact is not in any group or level, receives no manifest,
  sees none of my posts, cannot relay anything of mine; I see none of theirs.
- **Always labelled**: every screen with them shows *"You do not know this person. Nobody you
  know vouches for them."* and never shows sponsorships, even if they have some (brainstorm
  risk: scams on listings). Safety tips under the first message: meet in a public place, never pay
  in advance, Tilo has no payment and never will.
- **Expires after 30 days**, erased on both phones, unless the two people **meet**: the normal
  face-to-face handshake (P0-4 `Rencontre`) turns it into a real contact.
- Either side can end it at once (and hide the key).

### Delivery without exposing anyone's address

The first `Retour` (and later passage messages) is sealed in an `Enveloppe` and delivered by the
first path that works:

1. **Two-hop carriage over normal sync**: if the scanner and the author have contacts in common
   (frequent in a village), envelopes ride the existing sync like direct messages. The author
   then also sees "known via Marie": the strongest trust signal Tilo has.
2. **The point's channel room** (once gossip rooms exist): sealed, so readable only by the author.
3. **A community mailbox** (`boites`): a `noeud` running in relay mode accepts envelopes for the
   points it was asked to serve, keeps them at most 7 days, with size limits and proof of work;
   the author's devices collect them during their sync rounds. The mailbox sees recipient key,
   point id, size and timing, never the content.

Direct messages between real contacts keep the 0.4 promise ("never through a community relay").
The mailbox carries only sealed envelopes for passage contacts, which needs a one-line amendment
of `docs/CONCEPT.md` §5 (Decision 3).

## 8. The signer card (anti fake sticker)

Before **any** action, the app (and the web viewer) shows the signer card. The rule is P1-4:

- **Name as signed**, and a **human fingerprint**: three words derived from the key
  (word list in the interface language, e.g. *linde · brunnen · laube*) also printed in text
  under every QR by the poster generator. A sticker with another key shows other words.
- **How I know the signer**: Me / contact / known via Marie / sponsored by someone I know /
  verified via commune-x.ch / **unknown**.
- **Account age**, as provable: until P0-5 lands, the oldest of (first time I or my contacts saw
  this key, oldest verified sponsorship of this key); afterwards, the "observed" age of P0-5.
  A key younger than 30 days gets an amber banner: *"New account."*
- **Point age and expiry**, place (5 km zone) and kind.
- **Sticker memory**: the app remembers (locally) which key signed the points it scanned at a
  place; scanning a point of the same kind in the same zone signed by a different key for a known
  shop or place shows a red warning: *"Last time this shop's QR was signed by someone else."*
- **Mismatch hints**, computed locally and never stored: the point's zone is far from where the
  phone is (only if the person allowed location); the point claims a domain that fails
  verification.

## 9. Institutional accounts verifiable without a central server

A commune, school, association or hut publishes its keys **on its own website**:

```
GET https://commune-x.ch/.well-known/tilo.json      (static file, CORS: *)
{
  "tilo": 1,
  "nom": "Commune de X",
  "cles": [
    { "cle": "<64 hex>", "role": "communication", "depuis": "2027-01-10" },
    { "cle": "<64 hex>", "role": "voirie",        "depuis": "2027-02-01" }
  ],
  "revoquees": ["<64 hex>"]
}
```

- A point (or a post) signed by a listed key and carrying `domaine: "commune-x.ch"` shows
  **"verified via commune-x.ch"** and the date of the last check.
- The core stays network free: `institution::verifier(json, domaine, cle) -> Result<Role>`;
  the app or the viewer does the HTTPS fetch (no redirect to another domain, TLS required),
  caches the result 30 days, and re-checks when online. Verified results are also passed on with
  the point inside the sync (`VerificationDomaine { domaine, cle, verifie_le }`, not signed, only
  a hint: each device re-checks itself before showing the badge).
- Revocation: remove the key or list it in `revoquees`; devices drop the badge at the next check.
- What it proves: "whoever controls this website lists this key". It does not prove the domain
  is the real commune: lookalike domains (`cornmune-x.ch`) are the residual risk. Mitigation:
  show the domain in large type; optionally ship in the app a static list of official Swiss
  commune domains (Federal Statistical Office list) updated with releases, to mark "official
  commune" (Decision 6).
- Verified institutions get no extra reach. They may open `Pilier`/`Lieu` channels and consultative
  `Question`s without waiting for a score tier (Decision 5), with their own quotas.

## 10. The rotating QR: presence at an assembly

Use: an association's general meeting, parents' evening, neighbourhood assembly, the jury of a
village photo contest. Goal: **one ballot per key, cast by someone physically present**, without
any server.

```rust
pub struct ContenuSeance {
    pub organisateur: CleAuteur,
    pub votation: IdPoint,              // the Assemblee point
    pub cle_seance: CleAuteur,          // fresh key for this session only
    pub debut: u64, pub fin: u64,       // 10 min – 12 h
    pub pas_s: u16,                     // 30
    pub registre: Option<[u8; 32]>,     // optional hash of the members' key list (roll)
    pub adresse_seance: Option<String>, // optional: ephemeral endpoint of the session device
}
pub struct JetonPresence { pub seance: IdSeance, pub fenetre: u64, pub signature: Signature }
```

- The organiser's phone (or its linked computer, which already runs signed sessions) shows
  `pz1.<question + seance + token>`, re-rendered every 30 s. The token is the signature by
  `cle_seance` over `"tilo/presence/1" ‖ seance ‖ fenetre`.
- The voter scans, sees the signer card and the question, chooses, and the ballot
  (`"tilo/bulletin/2"`, carrying the token) goes **to the session device**: over the venue's local
  network (the session endpoint's local addresses; `Mode::Local` already runs Iroh without a
  relay, local discovery remains to be added) or, without a shared network, through the
  session's ephemeral endpoint over an Iroh relay. The session device accepts a ballot only if its own clock is within the
  token's window + 60 s, one ballot per voter key.
- `adresse_seance` is the address of a fresh endpoint on the organiser's device, valid only during
  the session, shown only on the room's screen: it is the venue's network, not a person's home
  (Decision 8).
- At closing the organiser signs `ContenuResultat` with the list of ballot hashes (P1-2); every
  voter's app checks its ballot is in it and flags an omission.
- **Counter-checks** against key farms and a token forwarded by chat to someone at home:
  1. the organiser types the **headcount** of the room (a show of hands, as today); the result
     shows *"52 ballots, 50 people counted"* and flags any excess;
  2. optional **roll** (`registre`): the association lists its members' keys (collected face to
     face during the year); only those ballots count, others are shown apart;
  3. the screen re-renders every 30 s and the device rejects late tokens, so a forwarded photo
     must be relayed live and used within ~90 s.
- Ballots are **signed and open** (like a show of hands, or a Landsgemeinde). Secret ballots are
  out of scope (Decision 9).

## 11. Quotas for shops and listings (no paid boost)

New constants in `limites.rs`, tier gates in `score.rs`. Receivers enforce what they can see
(P0-5): a device ignores points of a kind beyond the author's quota in the rolling window.

| What | Rule | Proposed numbers |
|---|---|---|
| Who may create points | tier gate | `Annonce`, `Recherche`: Sprout+; `Vitrine`, open `Lieu`: Young linden+; `Question`, `Article`: Linden+ (like votations / articles); `Assemblee`: Linden+ or verified domain |
| Listings | per rolling week by tier | Sprout 3, Young linden 5, Linden 8, Great linden 12 (`ANNONCES_SEMAINE`) |
| Lost / found | per rolling week | 1 (`RECHERCHES_SEMAINE`) |
| Active points at once | by tier | 3 / 6 / 12 / 20 / 30 (`POINTS_ACTIFS_MAX`) |
| Shop window updates | per day | 3 posts (`VITRINE_POSTS_JOUR`) |
| "Tonight's unsold goods" alert | per day, radius | 1 a day, radius ≤ 2 km (`ALERTE_RAYON_MAX_KM`) |
| Any point's broadcast radius | max | 5 km (`POINT_RAYON_MAX_KM`); a point is local by design |
| Paid visibility | none | no field in any structure can express priority; feeds stay chronological |

Nothing is for sale. A shop gets more room the same way a person does: by doing well.

## 12. "View without installing": the static web viewer

- A new crate `voir-web/` (WASM, wasm-bindgen, no framework or a tiny Leptos page) that depends
  on `noyau` without `sqlite`. It reads `location.hash`, decodes and verifies the point in the
  browser, and shows: the signer card, the point, its expiry, the promises, and the buttons
  *"Open in Tilo"* / *"Get Tilo"*. Size target: < 400 kB gzipped (the core without images).
- It never sends the fragment anywhere. The only optional request is the `.well-known/tilo.json`
  check for a claimed domain (stated on screen) and the `miroir` fetch for article bodies.
- Hosting: plain static files (GitHub Pages or any web host), reproducible build, the hash of
  `voir_web_bg.wasm` published in the release notes. Anyone may host a copy; the app accepts the
  payload from any host.
- Android App Links: `https://<tilo-domain>/.well-known/assetlinks.json` (static), so an installed
  app opens `/p#…` directly. Without the app, the page opens. iOS Universal Links later (and an App
  Clip only if an iOS app exists).
- Not in the viewer: voting, contacting, replying. Acting needs a key, so it needs the app.

## 13. Scenario map

Legend: **I** inline point, **C** point channel (gossip room), **P** passage contact + delivery,
**Q** consultative question, **R** rotating QR, **V** verified institution, **Q%** shop quotas,
**F** closed place (face-to-face membership).

| Scenario (brainstorm) | Point kind | Needs | Partner needed | Phase |
|---|---|---|---|---|
| Object for sale (street, flea market) | `Annonce` | I, P | none | 1 |
| Lost pet / object | `Recherche` | I, P (`Vu`), radius 5 km | none | 1 |
| Consultative place votation (poster, stall) | `Question` | I, Q, ballot delivery (P path) | none | 1 |
| Library of things (drill, ladder) | `Annonce { pret }` sticker on the object | I, P | none | 1 |
| Book box | `Lieu::BoiteALivres` | I, C (open) | none (box owner's consent) | 1 → 2 |
| Building hall | `Lieu::Immeuble` closed | I, C, F | none | 2 |
| Shop window | `Vitrine` | I, C, Q% | the shopkeeper | 2 |
| Evening unsold goods | `Vitrine` post with radius ≤ 2 km | C, Q% | shopkeeper | 2 |
| Farmers' market, producer's basket | `Vitrine` + reservation by passage message | C, P, Q% | producer | 2 |
| Independent journalist | `Article` flyer | I (summary), reference fetch, `miroir` | none (journalist is the author) | 2 |
| Craftsperson recommended by close ones | not a point: a discussion at 2 hops ("known via") | existing discussions | none | — |
| "Who can?" (help at 2 hops) | not a point: discussion / post at 2 hops | existing | none | — |
| Village car-sharing | `Lieu` (route) channel + passage messages | C, P | none | 2 |
| Village fete, concert, match | `Lieu::Evenement` (programme, lost & found, rides home) | I, C, P | organiser | 2 |
| Junior sports club | `Lieu::Club` closed | C, F | club | 3 |
| Wedding, birthday album | `Lieu::Evenement` closed, showcase keeps chosen photos | C, F | the hosts | 2 |
| Trail, lake, mountain hut | `Lieu::Sentier` / `Cabane` open, posts 7 days | I, C | hut warden / trail sign owner | 3 |
| Assembly votation | `Assemblee` | R, ballots to the session device, result with hashes | the association | 3 |
| Public pillar (water cut, snow, hours) | `Lieu::Pilier` | I, C, V, `miroir` | commune | 4 |
| Newcomers' welcome kit | a sheet of points (pillar, societies, neighbourhood) | I, C, V | commune | 4 |
| Village treasure hunt | chain of `Lieu` points, each a post by the school / tourist office | I, C (V optional) | school / tourist office | 3 |
| Neighbourhood memory (old building) | `Article` point on the building | I, reference fetch | owner of the wall | 3 |
| Village photo contest | `Lieu::Evenement` + closing `Question` | C, Q | organiser | 3 |
| Care home, crèche | `Lieu` closed, consent | C, F | institution | 4 (after encryption at rest) |

## 14. Residual risks and abuse cases

| Abuse | What limits it | What remains |
|---|---|---|
| **Fake sticker over a real QR** | signer card first, three-word fingerprint printed under the QR, sticker memory, "verified via" for institutions | a first-time scanner of an unknown shop cannot tell; the fake must still sign with its own key and expires in 7 days |
| **Scam listing** (advance payment, fake goods, phishing link) | passage label "you do not know this person", no sponsorships shown, no links clickable, no payment in Tilo, safety tips | people can still be fooled outside the app (bank transfer, Twint) |
| **Listing spam by a key farm** | tier gates, quotas, receivers ignore unsponsored authors in channels, proof of work on mailboxes | until P0-5, a modified client can claim any tier to *its own* device; other devices must verify |
| **Fake or manipulated place votation** | "consultative" always shown; one ballot per key; result shows breakdown *"38 voters, 21 sponsored, 6 known to you"*; results only at closing | a key farm can still inflate a consultative count; it is consultative on purpose |
| **Remote voting in an assembly** | 30 s tokens, late rejection, headcount cross-check, optional roll | a present person with several phones; the headcount check exposes it |
| **Organiser drops ballots** | signed result with ballot hashes (P1-2), each voter checks | the organiser can still refuse ballots at the door: voters see "not counted" |
| **Harassment through passage contacts** | 10 messages a week, text only, 30-day expiry, one-tap end and hide | a new key can open a new passage contact on another point: quotas on `Retour` per point (e.g. 3 per sender key) |
| **Lost-pet lure** ("I found your cat, come alone to …") | safety tips; the poster shows only a zone and a "last seen" description, never the owner's address | social engineering |
| **Shop creep** (ads disguised as posts) | quotas, ≤ 5 km, ≤ 2 km for alerts, no priority field, community reports | a shop with many staff accounts; reports and quotas per key |
| **Tracking scanners** | inline points contact nobody; fetches go to contacts, mailboxes or an institution's website | a mailbox operator sees timing and recipient keys of envelopes; a `miroir` host sees IPs like any website |
| **Lookalike institution domain** | domain shown large, optional official commune list | a lookalike that people do not read carefully |
| **Viewer domain taken down or compromised** | the app ignores the host; reproducible viewer build with published hash | people without the app lose the preview until a mirror exists |
| **Children's or residents' photos** | only in closed places, never inline, consent rule in the guide | consent is a social process, not a technical one |
| **Outdated printed point** (item sold, cat found) | expiry on the QR, withdrawal travels in the channel, "as signed on" date | a scanner offline sees the snapshot |

## 15. Decisions for the owner

1. **One URL format for every public QR** (`https://<tilo-domain>/p#pt1.…`, payload in the
   fragment), the app accepting the payload from any host. *Recommendation: yes.* It makes every
   phone camera work and keeps the web server blind.
2. **Inline by default, reference only when it does not fit** (article bodies, photos, living
   channels). *Recommendation: yes.* Most brainstorm scenarios then need no network to scan.
3. **Community mailboxes may carry sealed envelopes for passage contacts** (not for real
   contacts' direct messages), with an amendment of `CONCEPT.md` §5 to "direct messages between
   contacts never pass through a community relay; first contacts from a public point may, sealed".
   *Recommendation: yes*, with mailboxes optional and listed per point.
4. **Personal nodes do not serve points to strangers** until a spike proves an Iroh relay-only
   path never reveals the node's direct addresses. *Recommendation: yes (not now), revisit after
   the spike.*
5. **Domain-verified institutions skip the score gate for `Pilier`/`Lieu` channels, consultative
   questions and assemblies**, with their own quotas and no extra reach. *Recommendation: yes*;
   otherwise a commune waits weeks to reach Linden, which kills the pillar scenario.
6. **Ship a static list of official Swiss commune domains** in the app to show "official commune"
   next to "verified via". *Recommendation: yes, later (phase 4)*; it is data in the release, not
   a server.
7. **No Play install referrer**; after installing, the person rescans or the app reads the copied
   code once with consent. *Recommendation: yes*; one extra scan is cheaper than telling Google
   who installed from which poster.
8. **The assembly session may expose an ephemeral endpoint of the organiser's device** on the
   room's screen (venue network, fresh key, session only). *Recommendation: yes*; otherwise
   ballots need internet relays in the room.
9. **Assembly and place ballots stay signed and open** (like a show of hands); secret ballots are
   out of scope. *Recommendation: yes*, and say so on screen ("your vote is visible to the
   organiser and the audience").
10. **Who may create points**: listings and lost/found from Sprout, shop windows and open places
    from Young linden, questions and articles from Linden (as in §11). *Recommendation: yes*; the
    seller at a flea market must be able to print a listing on day one.
11. **Auto-follow the point's channel on first launch, neighbourhood at 5 km pre-ticked but
    visible**. *Recommendation: yes*; "the first screen is never empty" is the brainstorm's core.
12. **Name of the feature in the interface**: "point Tilo" / "Tilo-Punkt" / "punto Tilo" /
    "Tilo point" / "punto Tilo". *Recommendation: keep "point"* (short, works in all six languages).
13. **Points depend on P0-3 (signature contexts) and P0-4 (ephemeral invitations) landing first.**
    *Recommendation: yes*; build points on the new signing helper from the first commit, and never
    let a public QR carry an `inv1` invitation.

## 16. Implementation plan (ordered commits)

Prerequisites (security brief): P0-3 `signer_avec_contexte` merged; P0-4 ephemeral invitation
design validated. Each step: tests first, `cargo test -p noyau -p simulation`, CHANGELOG line.

**Core (`noyau`)**

1. `Core: add Tilo points data model and signature context` — `points.rs`: `IdPoint`,
   `ContenuPoint`, `GenrePoint`, `Point`, `PointPartage`, `verifier()` with per-kind bounds; new
   limits in `limites.rs`.
2. `Core: encode points as pt1 URL fragments` — postcard + deflate + base64url, size classes,
   refusal of personal addresses in `boites`/`miroir`; tests on sizes and tampering.
3. `Core: point quotas and tier gates` — `score.rs` gates, weekly counts, active points; tests.
4. `Core: follow points as channels` — `Canal::Point`, `Audience.points`, `integrer_canal`
   rules, withdrawal and revisions; storage in `Depot` (memory + SQLite).
5. `Core: replies to points and sealed envelopes` — `Retour`, `Enveloppe` (X25519 from ed25519,
   ChaCha20-Poly1305), proof of work; tests (only the author opens it).
6. `Core: passage contacts` — `passage.rs`, `Lien::Passage`, limits, expiry, upgrade on
   `Rencontre`; tests.
7. `Core: carry envelopes over normal sync` — `Demande.veut`, envelopes for contacts of contacts,
   bounded; tests.
8. `Core: signer card` — `Compte::carte_signataire(&PointPartage)` (lien, sponsors known, age,
   fingerprint words, sticker memory); word lists per language.
9. `Core: verify institution keys from tilo.json` — `institution.rs`, network free; tests with
   fixtures.
10. `Core: assembly sessions and presence tokens` — `seance.rs`, `bulletin/2`, result with ballot
    hashes (shared with P1-2); tests for late, forwarded and duplicate tokens.

**Simulation and demo**

11. `Simulation: points scenarios` — sale + passage contact, lost cat with "seen", place question
    with a key farm, building hall, assembly with headcount; guided tour steps.
12. `Demo: scan and create points` — a "points" view in the street (stalls, pillar, shop
    windows), a fake QR camera, signer card; six languages.
13. `Web viewer: static page for pt1 links` — `voir-web/` crate, build script, hash in release.

**App**

14. `App: scan and show points` — scanner recognises `pt1`/`pr1`/`pz1`, signer card, point
    screen, follow.
15. `App: create and print points` — forms per kind, size classes, PDF/PNG poster and sticker
    export with the three-word fingerprint and the promises.
16. `App: passage contacts and replies` — conversation screen with the label and limits.
17. `App: deep links and first launch on a point` — Android App Links, rescan / clipboard flow,
    auto-follow.

**Network (`noeud`)**

18. `Node: community mailbox` — relay mode accepts envelopes and public point payloads per
    point, limits, proof of work, expiry; phones collect during sync.
19. `Node: point channel rooms` — iroh-gossip room per point (with roadmap item 4).
20. `Node and app: assembly session endpoint` — ephemeral endpoint, local discovery, ballots to
    the session device.

**Docs**: `CONCEPT.md` (points, passage contacts, §5 amendment), `AGENTS.md` decision log,
`CHANGELOG.md` (new wire structures: `Demande.veut`, `bulletin/2`), the printable templates
(`design/affiches/`), and an institution guide for `tilo.json`.

## 17. Implementation status (2026-12-12)

Done (steps 1–18 of §16, step 10 without the app):

| Step | Where | Notes |
|---|---|---|
| 1–2 Data model, contexts, `pt1` encoding | `noyau/src/points.rs` | `IdPoint`, `ContenuPoint` (with `cree_le`, the date of revision 0, so renewals are verifiable), `GenrePoint` without `Assemblee` (the assembly question travels in the signed session, step 10), `RetraitPoint`, `PointPartage`; contexts `tilo/point/1`, `tilo/point-retrait/1`; size classes `FormatQr`; `Point::verifier` refuses invitations, IP literals, compact addresses, tickets and long opaque codes anywhere in the point (the signature covers them, so the decoder refuses the whole point rather than dropping fields) |
| 3 Quotas and tier gates | `noyau/src/score.rs`, `points_compte.rs`, `limites.rs` | numbers of §11; live points 0 / 3 / 6 / 12 / 20 by tier (Sursis to Grand tilleul), 30 for institutions; receivers cap 12 points of a kind per author and week, 30 live per author |
| 4 Points as channels | `noyau/src/points_compte.rs`, `canaux.rs`, `post.rs` | `Canal::Point`, `Audience.points` (at most one point, radius ≤ 5 km), `Lien::ViaPoint`; the point's author may always post in it (shop windows 3 posts a day, checked by receivers); open places accept sponsored authors; closed places accept only the author until membership lists exist (phase 2); points kept in the account settings (`point:<id>`), so memory and SQLite stores and backups carry them |
| 8 Signer card | `noyau/src/carte.rs`, `mots.rs` | 256 words per language, same row = same idea; the card shows the words in the reader's language and as printed (the point's language); account age counts only first sight on this device and sponsorships signed by people I know; sticker memory for shop windows and places (zone + kind + title) |
| 9 Institution keys | `noyau/src/institution.rs`, fixtures in `noyau/tests/fixtures/` | `verifier(json, domaine, cle)`, 30-day cache, revocation drops the badge at once; `declarer_institution` unlocks places and questions without tier |
| 11 Simulation | `simulation/src/points.rs` | sale, lost cat, place question, book box, fake sticker; point rooms simulated from the author's device; guided-tour step |
| 12 Demo | `demo-web/src/points.rs` | street elements in the Street tab, camera on nearby posters, signer card, follow, sold / found, news, printing with QR and promises |
| 13 Web viewer | `voir-web/` | static page, core in WebAssembly (~150 kB gzipped), optional explicit `tilo.json` check; `construire.sh` prints the wasm SHA-256 |
| 14–15 App | `app/lib/ecrans/points.dart`, `app/rust/src/api/points.rs` | Network → Points: scan (`pt1` from any host), signer card first, follow, create (gated), renew, withdraw, news, print sticker or poster as PNG with the fingerprint and promises; claimed domains checked over HTTPS without redirects |
| 17 Deep links and first launch | `MainActivity.kt`, `AndroidManifest.xml`, `app/lib/liens.dart`, `navigation.dart` | App Link filter for `https://ga3dtech.github.io/Tilo/p…`; opening from a point follows it and offers the neighbourhood at 5 km (pre-ticked, visible); a fresh account is offered once to read a copied code from the clipboard, with consent |
| 5 Replies and sealed envelopes | `noyau/src/retour.rs` | `Retour` (`GenreRetour::Contact` / `Vu` / `Vote` / `Message`, field `a` = recipient rather than `auteur_point`, so the author answers with the same structure), context `tilo/point-retour/1`; `Enveloppe` sealed with X25519 from the Ed25519 keys + ChaCha20-Poly1305, visible part (`pour`, `point`, `expire_le`) as associated data, ≤ 2 KiB, 7 days; proof of work 18 bits (`ENVELOPPE_TRAVAIL_BITS`) computed only when the point lists a mailbox. Kept apart from the jury's `courrier.rs` (source-routed along meetings, no associated data, no proof of work) |
| 6 Passage contacts | `noyau/src/passage.rs`, `Lien::Passage` | `contacter_point`, `signaler_vu`, `voter_point` (one per key, author-side tally `votes_point` with the share of known voters), `ecrire_passage`, `terminer_passage` (hides the key); 10 messages a week each way, 500 characters; 100 passage contacts at most, 30 "seen" a day per point; erased after 30 days, removed when a signed `Rencontre` is recorded; stored in settings |
| 7 Envelopes over sync | `noyau/src/synchro.rs`, `compte.rs` (`servir`), `passage.rs` | `Demande.enveloppes` (named so instead of `veut`), `Reponse::Contenu.enveloppes`; carriers keep envelopes for themselves or their own contacts (20 per depositor, 200 in all); "known via" on the passage contact; `Collecte.enveloppes` for the personal node |
| 10 Assembly sessions | `noyau/src/seance.rs`, `simulation/src/assemblee.rs`, demo `AssembleeSalle` | contexts `tilo/seance/1`, `tilo/presence/1`, `tilo/bulletin/2`, `tilo/resultat-seance/1` (a separate result context: the result carries counts, headcount and the ballots outside the roll); `pz1.` codes; window + 60 s; roll hash `registre`; no `Assemblee` point kind |
| 16 App | `app/lib/ecrans/passages.dart`, `points.dart`, `app/rust/src/api/passages.rs` | contact the seller / "I saw it" / vote on the point screen, tally for the author, *Passage contacts* list and conversation (labelled, safety tips, allowance, end), mailbox announcements fetched over HTTPS without redirects |
| 18 Community mailbox | `noyau/src/boite.rs`, `noeud/src/boite.rs`, `noeud/tests/boite.rs` | `Boite` (rules), `DemandeBoite` / `ReponseBoite` (`Publier`, `Deposer`, `Relever`, `Lire`), collection proof `tilo/boite/1` valid 5 minutes; `AnnonceBoite` at `/.well-known/tilo-boite.json` maps the URL to the relay's address; `noeud boite --url`, state persisted in `boite.postcard`; phones visit mailboxes at the end of each sync round; the point's mailbox carries both ways (the scanner collects there too) |

Remaining (not implemented):

- **Step 10, app side** and **step 20**: assembly screens in the app (show the rotating code,
  scan `pz1`, vote, close with the headcount) and the session endpoint (ballots to the session
  device over the venue's network or an ephemeral endpoint, local discovery).
- **Step 19** iroh-gossip rooms per point (revisions, withdrawals and channel posts of other
  people's points still travel on the real network only through mailboxes' `Lire` and contacts).
- Mailbox announcements must be served by the relay's operator over HTTPS; nobody hosts a
  mailbox yet. A scanner's app does not yet fetch a point's newest state from its mailbox
  (`Noeud::lire_dans_boite` exists).
- Results of place questions are seen by the author only (no signed result published to
  voters yet).
- The `pr1` (reference) prefix, photos by reference, the `miroir` fetch.
- Hosting: choose the Tilo domain; App Links need `/.well-known/assetlinks.json` at the **root**
  of the viewer's host (not possible on a GitHub project page), with the release signing
  certificate's SHA-256; then update `VISIONNEUSE` and the manifest's host.
- The printable templates of `docs/ADOPTION.md` §7 (`design/affiches/`), mismatch hints (point
  zone far from the phone), the official list of Swiss commune domains (decision 6, phase 4).
