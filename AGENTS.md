# AGENTS.md — Tilo project DNA

Read this first, whether you are a human developer or an AI coding agent. It keeps the project
on course across sessions. Product intent lives in [docs/CONCEPT.md](docs/CONCEPT.md); this file
is about **how we build**. Keep both up to date in the same commit as the change that affects them.

## 1. Mission in one paragraph

Tilo is a local, trust-based, peer-to-peer social network: real people, real names, added face
to face, exchanging short, light, expiring posts without any central server. Capacity is earned
by participating well (*you can do more when you do well*). Everything else follows from that.

## 2. Non-negotiable invariants

Do not break these without an explicit decision from the project owner (log it in §9):

1. **No central server.** Every feature must work device-to-device; relays and personal nodes are optional helpers.
2. **Everything authored is signed** (ed25519). Never accept unsigned or unverifiable data from peers.
3. **The author controls visibility**, including on copies already received (per-recipient manifest).
4. **Light and expiring.** Limits live in `noyau/src/limites.rs`; posts expire after 7 days unless in the showcase.
5. **Earned capacity.** New powers are gated by the experience score and bounded by quotas (`noyau/src/score.rs`).
6. **Minimal location.** Only a 5 km zone (geohash) is stored by default.
7. **The core stays network-free** (`noyau` has no networking and compiles to WebAssembly without the `sqlite` feature).
8. **No ads, no ranking algorithm, no public like counts.**

## 3. Architecture

```
noyau/        Core (Rust): rules, data model, storage trait, sync protocol. No I/O besides storage.
  compte.rs     Facade `Compte`: the account; all rules are decided here
  post.rs       Posts, audiences, manifests, languages, publication kinds
  score.rs      Experience score, tiers, unlocks, quotas
  limites.rs    Every limit in one place
  depot.rs      Storage trait `Depot` + in-memory implementation
  stockage.rs   SQLite implementation (feature "sqlite")
  synchro.rs    Transport-independent sync protocol (Demande / Reponse)
  canaux.rs     Public channels: topics, neighbourhood, showcases
  pilotage.rs   Remote control from a linked computer (signed commands)
  appareils.rs  Same-owner devices: phone ↔ personal node snapshot/collection, signed device list
  …
noeud/        Iroh transport + CLI `noeud` (personal node, Raspberry Pi; scripts in noeud/pi/)
simulation/   Simulated world (devices, sleep, network, time) used by tests and the demo
demo-web/     Leptos/WASM demo running the real core; fastest place to prototype UX
app/          Flutter app; app/rust is the bridge crate `pont` (flutter_rust_bridge 2.13.0)
docs/         Concept, personal node guide, exploratory testing (docs/exploration/ = session notes)
```

Data flow: UI (Flutter or Leptos) → `Compte` (noyau) → `Depot` (SQLite / memory);
sync: `Compte::demande` → transport (Iroh or simulation) → `Compte::repondre` → `Compte::integrer`.

New features are built **core first** (with tests in `noyau`), then the **demo** (to validate the
UX quickly), then the **Flutter app**, then the **real network** (`noeud`).

## 4. Language conventions

- **Identifiers are in French** (historical, kept on purpose; do not mass-rename).
- **All documentation, comments, commit messages and PR texts are in English.**
- **User-facing text is translated** into the six interface languages: `fr`, `it`, `de`,
  `gsw` (Swiss German), `en`, `es`. Never hard-code UI text in one language:
  - demo-web: `demo-web/src/i18n.rs`
  - Flutter: `app/lib/i18n.dart`
  When you add a string, add it in all six languages (a reasonable machine translation is fine;
  native speakers will polish later). French is the reference language.

### Glossary (French identifier → meaning)

| Identifier | Meaning | Identifier | Meaning |
|---|---|---|---|
| `noyau` | core | `noeud` | node |
| `compte` | account | `depot` | store / repository |
| `identite` | identity (key pair) | `cle` / `CleAuteur` | key / author public key |
| `contact` | contact | `invitation` | invitation (QR) |
| `parrain`, `parrainage`, `filleul` | sponsor, sponsorship, sponsee | `confiance`, `lien` | trust, link |
| `post`, `brouillon` | post, draft | `fil` | feed |
| `relais`, `relayer` | relay, to relay | `vitrine` | showcase |
| `audience`, `cercle`, `groupe`, `niveau` | audience, circle, group, level | `rayon` | radius |
| `sujet` | topic (#hashtag) | `quartier` | neighbourhood |
| `manifeste` | per-recipient manifest | `pause`, `suspendre` | pause, suspend |
| `masquer`, `restreindre` | hide, restrict | `signalement`, `moderation` | report, moderation |
| `score`, `palier`, `sanction` | score, tier, sanction | `quota` | quota |
| `langue` | language | `genre` | publication kind |
| `discussion`, `reponse` | discussion, reply | `article` | article |
| `votation`, `bulletin`, `resultat` | votation, ballot, result | `synchro`, `bilan` | sync, sync report |
| `noeud perso` | personal node | `hebergement` | temporary hosting |
| `pilotage`, `ordinateur lié` | remote control, linked computer | `sauvegarde` | backup |
| `reglage` | setting | `horloge` | clock |

## 5. Everyday commands

```bash
cargo test --workspace --exclude demo-web --exclude pont   # all Rust tests (~1 min, one test uses the real Iroh network)
cargo test -p noyau                                       # core only (fast)
cargo check -p pont                                       # bridge compiles
./demo-web/construire.sh                                  # rebuild the web demo into demo-web/dist
python3 -m http.server 8765 -d demo-web/dist              # serve the demo (port 8000 is often taken)
./noeud/pi/construire_pour_pi.sh                          # cross-compile noeud for a Raspberry Pi
cd app && flutter build apk --release                     # APK for real phones (~3 min once cached)
cd app && flutter_rust_bridge_codegen generate            # after changing app/rust/src/api/*
cd app && flutter analyze && flutter run
```

Setup from scratch: `bash installer_linux_mint.sh`.

## 6. Working rules

- **Commit as you go**, one coherent step per commit, message in English, imperative mood
  ("Add votation tally"). Run the relevant tests before committing.
- Work on a branch, not directly on `main`.
- **Rebuild `demo-web/dist`** when you change the core or the demo (it is committed so the demo can
  be published as static files).
- **Regenerate the bridge** when you change `app/rust/src/api/*` (generated files are committed).
- Changing a signed structure (`ContenuPost`, manifests, ballots…) changes the wire and storage
  format: bump the format version where there is one and note the incompatibility in `CHANGELOG.md`.
- Put new limits in `limites.rs`, new score rules in `score.rs`; never scatter magic numbers.
- Tests: core rules get unit tests in `noyau`; multi-device behaviour gets a scenario in `simulation`.
- Keep the demo's guided tour working when you change behaviour it shows.

## 7. Resuming work (checklist for a new session)

1. Read this file, then `docs/CONCEPT.md`, then the top of `CHANGELOG.md`.
2. `git log --oneline -15` and `git status` to see where things stopped.
3. Run `cargo test -p noyau -p simulation` to check the baseline.
4. Look at §8 for the current state and next steps; update it before you finish.

## 8. Current state and next steps

State (0.6, in progress): see `CHANGELOG.md`. First real test on two Android phones done (sync,
publish, edit, suspend, delete work). Personal node works over the real network (tested end to
end on one machine; to be tried on a real Pi). Languages are done in the core, the demo and the
Flutter app; discussions, articles and votations are done in the core, the simulation and the demo.
Next steps, roughly in order:

1. Try the personal node on a real Raspberry Pi with two phones; run the exploratory charters in
   `docs/TESTS_EXPLORATOIRES.md` and turn findings into automated tests.
2. Try the new Flutter screens (messages, score, discussions, articles, votations, sponsorship,
   topics, neighbourhood, main street, backup, linked computers) on real phones. Known gaps:
   moderation/juries in the app, sponsorships travel by a `par1…` QR code (not by sync yet).
3. Background sync on Android (WorkManager / foreground service) so a phone without a node still
   catches up regularly.
4. Real network for topics, neighbourhood, moderation, discussions and votations (iroh-gossip rooms;
   ballots already travel with the normal sync).
5. Text still built in French by the core/simulation and shown as is: trust line ("Contact direct ·
   parrainé·e par …"), audience description in the app, post states, journal events, core error
   messages. Make them structured (enum + data) so each interface translates them.
6. Sanctions as signed decisions verified by other devices (score no longer only local).
7. Encryption at rest (SQLCipher) and per-post keys (crypto-shredding) — matters more now that a
   node keeps a copy at home.
8. Per-device sub-keys (personal node no longer shares the phone key).
9. Web client for the linked computer (Iroh in WASM).
10. `noeud` CLI: `--langue` on `publier`, commands for discussions, articles and votations.
11. Native-speaker review of the it/de/gsw/es translations.

## 9. Decision log

Append, newest last. One line each: date — decision — reason.

- 2026-12-11 — Project renamed Tilleul → Tilo. — Shorter, works in all national languages.
- 2026-12-11 — Docs and comments in English, identifiers stay French. — Open to international
  contributors without a risky mass rename.
- 2026-12-11 — Six interface languages: fr, it, de, gsw, en, es. "Local dialect" = Swiss German. — Swiss audience.
- 2026-12-11 — Discussions, articles, votations gated by score tier and weekly quotas. — *You can do
  more when you do well*; keep these formats deliberate.
- 2026-12-12 — Personal node shares the phone's identity and is paired by QR code; contacts learn
  its address from a signed device list. — Fastest way to make posts flow while phones sleep,
  without any central server; per-device sub-keys come later.
- 2026-12-12 — Exploratory test sessions are part of the process (docs/TESTS_EXPLORATOIRES.md). —
  Real phones and real networks find what unit tests do not.
