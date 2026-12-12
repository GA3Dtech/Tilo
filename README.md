# Tilo — a local, trust-based social network · prototype 0.5

Real people, under their real names, who add each other face to face and exchange
short, lightweight posts peer to peer. No central server: the data stays on the devices.

License: AGPL-3.0-or-later (see `LICENSE`).

- **Concept and philosophy**: [docs/CONCEPT.md](docs/CONCEPT.md)
- **Working on the code (humans and AI agents)**: [AGENTS.md](AGENTS.md)
- **Version history**: [CHANGELOG.md](CHANGELOG.md)

## What it does

- **Meet, then connect**: contacts are added in person (invitation / QR code). Sponsorships
  ("parrainages") are signed and travel with invitations, so every post shows how you know
  its author ("direct contact · sponsored by …", "known via …").
- **Short, light, current posts**: 500 characters, one light picture or short GIF. Posts expire
  everywhere after 7 days, except the few the author keeps in their showcase ("vitrine").
- **You decide who sees what**: groups (Family, Work, Neighbours, Acquaintances) with 3 levels,
  a radius in km, public topics (#rust…), and a global pause switch. A signed per-recipient
  manifest makes restrictions, edits and deletions apply to copies already received.
- **Relays, not algorithms**: people relay posts to their own contacts (at most 3 hops,
  signature chain preserved). Authors choose whether a post may be relayed.
- **Moderation by sponsors**: reports are judged by the author's sponsors; an experience
  score rewards steady, careful participation and unlocks more capacity.
- **Languages**: the interface switches between French, Italian, German, Swiss German,
  English and Spanish; every post announces its language and the feed can be filtered by language.
- **Advanced publications for experienced members**: discussions, articles and votations,
  unlocked by score and limited in quantity (see the concept).
- **Personal node, linked computer, encrypted backup**: a Raspberry Pi can serve your posts
  while your phone sleeps; a computer can drive your phone through signed commands; an
  encrypted backup (Argon2id + ChaCha20-Poly1305) restores your account on a new device.

## Repository layout

```
noyau/        Rust core, no networking: identity, posts, relays, showcase, media, sync protocol
              (feature "sqlite" by default; without it, compiles to WebAssembly)
noeud/        Real networking with Iroh + command-line tool (personal node, Raspberry Pi)
simulation/   Simulated world: devices, sleep, virtual network and time (native tests)
demo-web/     Interactive web demo in Leptos (WebAssembly), running the real core
app/          Flutter app; app/rust = bridge crate "pont" (flutter_rust_bridge 2.13.0)
docs/         Concept and design documents
```

Code identifiers are in French (historical choice, kept on purpose); all documentation and
comments are in English. See [AGENTS.md](AGENTS.md) for the glossary.

## Quick start

One-shot setup on Linux Mint / Ubuntu (Rust, WebAssembly, Flutter, Android SDK, emulator):

```bash
bash installer_linux_mint.sh            # --sans-android: Rust + web demo only
```

Tests:

```bash
cargo test --workspace --exclude demo-web --exclude pont
```

Two real peers on one machine (Alice and Bob over Iroh):

```bash
./essai_local.sh photo.jpg animation.gif
```

### Web demo

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # same version as the wasm-bindgen crate
./demo-web/construire.sh
python3 -m http.server 8765 -d demo-web/dist      # then http://localhost:8765
```

`demo-web/dist/` (3 files, ~2.6 MB of which most is WebAssembly) can be published as is on
any static hosting.

### `noeud` command-line tool

```bash
noeud --dossier alice creer --nom "Alice Martin" --lat 46.52 --lon 6.63
noeud --dossier alice rencontrer                # meet: shows a 10-minute code, compare 4 digits
noeud --dossier bob scanner rdv1…               # the other side of the meeting
noeud --dossier alice invitation                # online invitation (inv2, 30 days, online contact only)
noeud --dossier alice ajouter inv2…
noeud --dossier alice publier "Text" --fichier photo.jpg [--non-relayable] \
      [--groupe famille:1]… [--rayon 5] [--sujet rust]   # no choice: all contacts
noeud --dossier alice classer "Bob Favre" famille 1
noeud --dossier alice modifier ab12cd34 "New text"
noeud --dossier alice suspendre ab12cd34 [--reactiver]
noeud --dossier alice pause [--reactiver]
noeud --dossier alice fil                       # each post shows a short id [ab12cd34]
noeud --dossier alice relayer ab12cd34 --commentaire "Might interest you"
noeud --dossier alice vitrine ab12cd34
noeud --dossier alice servir                    # continuously: serves and syncs every 30 s
```

Without `--local`, the node uses n0's public relays (the Iroh team). With `--local`, it stays
on the local network.

### Flutter app

See [app/README.md](app/README.md). In short, from `app/`:

```bash
flutter_rust_bridge_codegen generate
flutter run
```

## Known limitations

- Posts are **not encrypted at rest yet**: per-post crypto-shredding is simulated in the demo by
  deleting copies; the community relay keeps posts in clear; SQLite is not encrypted (SQLCipher planned).
  Direct messages are stored in clear on both devices (the Iroh transport is encrypted).
- **One key per account**: the personal node shares the phone's key; per-device sub-keys will come later.
- Topics, neighbourhood channel, explorer, moderation, discussions, articles and votations live in
  the core and the demo, **not yet on the real Iroh network** (iroh-gossip rooms to do).
- Tiers are verified by the receivers (`docs/design/score-verifiable.md`) and reports are judged
  by a random jury whose decisions anyone can verify (`docs/design/jury.md`), but both travel only
  with the normal sync between contacts: an isolated device may miss a decision for a while, and
  jury mail is slow (a few sync rounds per hop). The observed tier is recomputed on each use (no
  cache yet). A person with several phones can still "meet" themselves; for outsiders their tier
  stays low unless real people they know met them. In very small communities there may be no
  jury at all (then the post is hidden for the reporter only, nobody is sanctioned).
- A contested decision is voided, but it is not drawn again automatically yet.
- The personal node receives the phone's secret key at pairing (protected by a verification code
  compared on both screens); a stolen node is a stolen identity until per-device sub-keys exist.
- Fuzzing is not set up yet (a no-panic test on random bytes stands in); security policy and
  reporting: [SECURITY.md](SECURITY.md), threat model: [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md).
- The real web client for the linked computer is still to be assembled (Iroh already compiles
  to `wasm32-unknown-unknown` with the `tls-ring` feature).
- The app cannot link a computer yet (it can only list and unlink), and has no screen for
  sharing the exact position.
- Some text is still produced in French by the core and shown as is in every language (trust line,
  audience in the app, journal events, error messages). Translations into Italian, German, Swiss German
  and Spanish are machine-made and need a native-speaker review.
