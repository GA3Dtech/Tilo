# Changelog

## 0.7 (in progress)

Security hardening before a public beta (brief: `docs/THREAT_MODEL.md`).

- **Sponsoring requires a contact met in person** (P0-1): a stranger's invitation used to be
  accepted, with +10 points.
- **Sponsorship points are capped** (P0-2): only from / to contacts met in person, at most
  `PARRAINAGES_COMPTES_PAR_PERIODE` (3) counted per direction every 30 days, once per person,
  and divided by `1 + shared sponsors` in dense rings. A ring of 21 colluding accounts no longer
  reaches Tilleul within 30 days (it reached Grand tilleul on day one).
- **Domain-separated signatures** (P0-3): every signed object is signed over
  `len(context) || context || postcard(content)` with a versioned context (`tilo/post/1`,
  `tilo/manifeste/1`, `tilo/parrainage/1`, `tilo/message/1`, `tilo/bulletin/1`,
  `tilo/appareils/1`, `tilo/pilotage/2`, `tilo/preuve/3`), and verified with `verify_strict`.
  A signature made for one kind of object is rejected for every other.
- **Votation integrity** (P1-2): the author only accepts ballots from contacts inside the
  votation's audience; at closing they sign the list of the ballots counted (`ResultatSigne`,
  context `tilo/resultat/1`, new field `resultats` in the sync response). Others count only the
  listed ballots, and a voter whose ballot was left out sees a warning (app and demo).
- **Stronger backups** (P1-5): format `TILO-SAUVEGARDE-2` writes its Argon2id parameters in
  the header (64 MiB, 3 iterations, 1 lane; forged costly headers are refused); weak
  passphrases are refused (16 characters and 3 words at least) and the app can propose a
  generated one. Format 1 backups are still read.
- **Exact-position sharing expires** after 30 days and must be confirmed again (P1-6);
  `qui_voit_ma_position` lists who sees it; stopping is silent for the others.
- **Personal node pairing shows a verification code** on the node's terminal and on the phone;
  the phone hands over the account key only after the person confirms they match (a fake node
  QR code used to receive the key).
- **Proof of meeting** (P0-4, P1-4, design `docs/design/preuve-de-rencontre.md`): "met in person"
  is now a `Rencontre` signed by both people at the same moment. *Meet* shows a signed QR code
  (`rdv1…`, context `tilo/invitation/1`) valid 10 minutes and usable by up to 10 people, each
  once; the scanner connects directly (Iroh, `tilo/rencontre/0`), both screens show who the other
  is (name, 6-digit key fingerprint, sponsors you know, "known since", or "new to you") and the
  same 4 digits; after both confirm, both sign the meeting (`tilo/rencontre/1`). Without network,
  the scanner shows its signed half (`rdm1…`) for a second scan and receives the countersigned
  meeting with the next sync (`Reponse::Contenu.rencontres`). App: *Meet someone* in the
  Network tab (my code with a 10-minute ring, or scan theirs), confirmation screen, contact cards
  "met on …" / "online contact" / "to confirm" with *Confirm our meeting*; demo: digits shown
  and a "no network" option; CLI: `noeud rencontrer` and `noeud scanner`.
- **Sponsorships carry the meeting** (`tilo/parrainage/2`): `ContenuParrainage.rencontre` names
  the sponsor–sponsee `Rencontre`, which travels with the sponsorship; anyone rejects a
  sponsorship whose meeting is missing, between other keys, or later than the sponsorship.
  Sponsoring and sponsorship points require a signed meeting (replaces the P0-1 flag).
- **Online invitations** (`inv2…`, `tilo/invitation-durable/1`): signed, dated, valid at most
  30 days, may be sent by chat; they create an *online* contact only, never "met". Unsigned
  `inv1…` invitations are refused.
- **Robustness** (P2): sync answers beyond the limits in `limites.rs` (posts, messages, ballots,
  results, sponsorships, manifest entries) are refused as a whole; received GIFs are checked
  frame by frame; picture decoding has hard size and memory limits (decompression bombs);
  decoding random bytes is covered by a no-panic test (until real fuzzing).
- **Linked computer**: links with full rights last at most 7 days, read-only links 30 days.
- `SECURITY.md` (private reporting), CI workflow (tests, WebAssembly build of the core,
  `cargo deny`, `cargo audit`).
- **Light and dark mode** in the app (Me → Appearance, also on the welcome screen: like the
  phone, light or dark; the drawn street turns to evening in dark mode) and in the web demo
  (header picker, kept in the browser).
- **Keeping contacts up to date**: filter the contact list by group, by recent contacts (added in
  the last 30 days) and by contacts still to file, sort by name or newest first; **private
  hashtags** on Pro and Acquaintance contacts (`#plombier`), stored on my devices only and never
  sent to anyone (`noyau/src/etiquettes.rs`). App and demo.
- **Tiers are verified by the receivers** (P0-5, `docs/design/score-verifiable.md`): every
  author hands their contacts an evidence bundle (`Attestations`: their signed meetings, at most
  64, and sponsorships received, at most 32, ≤ 24 KiB); each receiver computes the author's
  *observed* score from evidence anchored on its own contacts met in person (meetings +6 / +2,
  sponsorships +10 / +3 with the P0-2 caps, seniority, activity it saw itself, −25 / −10 / −5 for
  jury decisions; `Compte::score_observe`). `Compte::integrer` (and topic channels) refuse an
  advanced publication whose root author's observed tier or weekly quota does not allow it, one
  signed more than 10 minutes ahead, and every post of an author under an observed block;
  refusals count in `Bilan.rejetes` (`Bilan.rejetes_palier` for tier and quota) and the author
  is told ("not accepted by N contacts"). Relays carry the root author's bundle; a requester may
  ask for bundles of people two meetings away. The local score is for the person's own screen.
- **Moderation by a random jury** (P1-1, `docs/design/jury.md`), in the core: a report hides the
  post for the reporter only; the reporter's device draws 5 jurors (3 at 3 hops or with few
  people; none below 3) at two meetings from the author, seeded by the post, excluding the
  author's met contacts, its sponsorship circle and the reporter's sponsors and sponsees; it sends
  them the signed report by **sealed mail** (X25519 + ChaCha20-Poly1305) routed along signed
  meetings, never through the author, carried by the sync (8 envelopes per contact per day);
  silent jurors are replaced after 72 h, cases close "not judged" after 7 days; the decision
  (case, signed verdicts, majority) is published after a random delay, verified by every device
  and applied (post removed everywhere, or hidden until edited). The reporter is never named.
  An author can contest a decision that left out eligible people. New signature contexts
  `tilo/signalement/1`, `tilo/verdict/1`, `tilo/contestation/1`. The simulation's sponsor vote is
  gone: the simulation, the demo and its guided tour run on the core jury; the app can report a
  post and has a Jury screen (cases to judge, decisions about my posts).
- **Incompatible wire change (P0-5, P1-1)**: `Demande` gains `attestations_connues`,
  `attestations_de`, `decisions_connues`, `refuses`, `courrier_recu`; `Reponse::Contenu` gains
  `attestations`, `attestations_tiers`, `decisions`, `contestations`, `courrier`, `refus`;
  `PublicationSujet` gains `attestations`. Network protocols bumped to `tilo/sync/2` and
  `tilo/noeud-perso/2`. Storage: no schema change (bundles, decisions, cases and mail live in
  settings); the personal node keeps the bundles and decisions it fetched. Advanced
  publications from authors your device has no evidence about are now refused.
- **Incompatible change (proof of meeting)**: invitations (`inv1` refused, `rdv1` / `rdm1` /
  `inv2` added), sponsorships (`tilo/parrainage/2` with the meeting) and the sync response (new
  field `rencontres`) change format; SQLite schema 5 adds the meeting of each contact. Contacts are
  kept: those met before are shown "met (to confirm)" until the next meeting (one tap: *Confirm
  our meeting*); they stay in groups and feeds but cannot be sponsored and earn no points. Stored
  and received sponsorships are dropped and must be given again after a signed meeting. Backups
  from before are still read (contacts kept as "to confirm", sponsorships dropped).
- **Publishing on GitHub Pages** (`docs/PUBLICATION.md`): the demo at `ga3dtech.github.io/Tilo/`,
  the point viewer at `/Tilo/p/` (workflow `pages.yml`), the root site with `assetlinks.json` for
  App Links prepared in `deploiement/`; release APKs are signed with a key kept outside the
  repository (`app/android/creer_cle_publication.sh`), falling back to the debug key.
- **Dependencies**: rusqlite 0.44 (bundled SQLite 3.54, fixes RUSTSEC-2026-0459); workspace
  crates marked `publish = false`; RUSTSEC-2026-0620 (curve25519-dalek 4, AVX-512 backend only)
  documented as not applicable in `deny.toml` until ed25519-dalek 3 is adopted.
- **Easy install and updates for testers**: the APK is published as a GitHub release
  (`deploiement/publier_apk.sh`); the point viewer's "Get Tilo" and the demo link straight to
  `releases/latest/download/tilo.apk`; the app checks for a newer release once a day (can be
  turned off) and in Me → App update. App version 0.7.0 (was 0.1.0).
- **First-launch introduction** (six short pages, six languages; again from Me), and an eye
  button to show the backup passphrase while typing it.
- **Incompatible wire and storage change**: signatures from 0.6 no longer verify. The network
  protocols are bumped (`tilo/sync/1`, `tilo/noeud-perso/1`, `tilo/pilotage/1`,
  `tilo/liaison/1`) so 0.6 and 0.7 devices refuse each other cleanly. Testers: install the new
  version on every phone and node; received sponsorships must be given again, posts from
  before the update stop travelling (they expire within 7 days anyway).

### Tilo points (adoption, `docs/design/points-tilo.md`)

- **Tilo points** (`docs/design/points-tilo.md`, core): signed public objects attached to a
  place or a thing (listing, lost / found, shop window, place channel, place question, article
  flyer), `noyau/src/points.rs`. New signature contexts `tilo/point/1` and
  `tilo/point-retrait/1`. A QR holds `https://…/p#pt1.<base64url(deflate(postcard))>`: the
  payload is in the fragment, accepted whatever the host, and checked offline. Per-kind
  lifetimes and renewals, size classes (sticker 450, A6 800, poster 1 200 characters); a point
  never carries an invitation (`inv1`/`inv2`) or a personal network address (IP literals,
  `a1.…`, tickets, `http://` are refused in mailbox hints, mirrors and text).
- **Replies to points and sealed envelopes** (`noyau/src/retour.rs`): contact the seller,
  "I saw it" on a lost / found poster, a vote on a place question, and later passage messages
  are one `Retour` signed under `tilo/point-retour/1`, sealed in an `Enveloppe` for its
  recipient only (X25519 derived from the Ed25519 account keys, ChaCha20-Poly1305, the visible
  part — recipient, point, expiry — authenticated as associated data; ≤ 2 KiB, 7 days), with a
  proof of work (18 bits) when a community mailbox may carry it.
- **Passage contacts** (`noyau/src/passage.rs`, `Lien::Passage`): the weak link opened by a reply
  to a point. Not a contact: no group, no manifest, no feed, no relay; always labelled "you do not
  know this person", never with sponsorships; 10 messages a week each way, 500 characters, text
  only, no invitation or address inside; erased after 30 days unless the two people meet (a
  signed `Rencontre` removes the passage record); either side can end it and hide the key. Votes
  on a place question are counted by its author, one per key, with the share of voters they
  know (a key farm shows as a crowd of strangers).
- **Envelopes over normal sync** (two hops): a sync request hands my outbox to the contact I sync
  with; that contact keeps envelopes for itself or for one of its own contacts (20 per
  depositor, 200 in all, until they expire) and hands them over in its next answer. The
  recipient sees "known via Marie". A personal node passes the raw envelopes it received to the
  phone (`Collecte.enveloppes`).
- **Community mailbox** (`noyau/src/boite.rs`, `noeud/src/boite.rs`, `noeud boite --url …`): a
  relay keeps the public state of the points that list its URL (newest revision, withdrawal)
  and sealed envelopes about them (proof of work, 100 per point, 7 days), and hands envelopes
  only on a fresh signed collection proof (`tilo/boite/1`, 5 minutes). Its address comes from an
  announcement at `<url>/.well-known/tilo-boite.json`; phones visit the mailboxes of their
  points and passage contacts at every sync round (protocol `tilo/boite/1`).
- **Assembly sessions** (`noyau/src/seance.rs`): an organiser signs a session (`tilo/seance/1`)
  with a fresh session key, the question and a 30 s step; the room's screen shows `pz1.` codes
  whose token is signed by the session key (`tilo/presence/1`); ballots (`tilo/bulletin/2`)
  carry the token and are accepted by the session device only within the token's window + 60 s,
  one per key; the signed result (`tilo/resultat-seance/1`) lists every ballot fingerprint, the
  headcount and the ballots outside the members' roll. The question travels in the session
  (no `Assemblee` point kind). Core, simulation and demo; the session endpoint (step 20) and the
  app are not done.
- App: contact the seller / "I saw it" / vote from the point screen, *Passage contacts* screens
  (labelled, safety tips, weekly allowance, end), mailbox announcements fetched over HTTPS.
  Demo: the same in the street, and an assembly panel with the rotating QR. Simulation: every
  point lists the neighbourhood mailbox; scenarios for the sale, the cat, the place question and
  the assembly.
- **Incompatible wire change (points replies)**: `Demande` gains `enveloppes`,
  `Reponse::Contenu` gains `enveloppes`, `Collecte` gains `enveloppes`; new signature contexts
  `tilo/point-retour/1`, `tilo/boite/1`, `tilo/seance/1`, `tilo/presence/1`, `tilo/bulletin/2`,
  `tilo/resultat-seance/1`; new protocol `tilo/boite/1`. The sync protocol name was already
  bumped to `tilo/sync/2` in this version. Storage: no schema change (passage contacts, outbox,
  carried envelopes, votes and mailbox addresses live in settings); `Bilan` gains `enveloppes`.
- **Point quotas and tier gates** (`score.rs`, `points_compte.rs`): listings and lost / found
  from Sprout (listings 3 / 5 / 8 / 12 a week by tier, lost / found 1), shop windows and open
  places from Young linden, questions and article flyers from Linden; live points 3 / 6 / 12 /
  20; renewals count in the quota. Receivers keep at most 12 points of one kind per author and
  week and 30 live points per author, whatever tier is claimed.
- **Points as channels**: `Canal::Point`, new audience field `Audience.points` (posts in a
  point's channel), `Lien::ViaPoint`. The point's author may always post in it (shop windows:
  3 posts a day, checked by receivers too); open places accept sponsored authors. Revisions
  replace older ones (same kind and creation date), signed withdrawals (sold, found,
  withdrawn) end a point everywhere; known points are stored in the account settings
  (memory and SQLite), forgotten after expiry.
- **Institution keys from `.well-known/tilo.json`** (`institution.rs`, network free): a key
  listed (and not revoked) by a domain is "verified via <domain>" for 30 days. A verified
  institution may open places and questions without waiting for a tier (own quotas: 10 a
  week, 30 live).
- **Signer card** (`carte.rs`, anti fake sticker): name as signed, three-word fingerprint
  (256-word lists in the six languages, same row = same idea; printed under every QR), how I
  know the signer (me, contact, verified via a domain, known via a contact, sponsored by a
  contact, unknown), since when the key is known (first scan here, or sponsorships by people I
  know), "New account" under 30 days, and sticker memory: a shop window or place signed by
  another key than the one first scanned there raises a warning.
- **Simulation: points scenarios** (`simulation/src/points.rs`): a bike for sale scanned by a
  stranger and marked sold, a lost cat with updates to its followers, a place question under
  the linden (Linden tier), a book box open to sponsored neighbours, a fake sticker over a
  shop window. Point rooms are simulated like topics (revisions and withdrawals included). New
  guided-tour step "Tilo points in the street".
- **Demo: points in the arcaded street** (Street tab): shop windows under the arches, market
  stalls, notices on the fountain, a question under the linden, a book box; a simulated camera
  scans the posters around the person and shows the signer card first; follow / unfollow,
  mark sold / found / withdrawn, news in a point's channel, and "Print a point" with the QR
  code, the three-word fingerprint and the three promises. Six languages.
- **Web viewer** (`voir-web/`): a static page that reads `#pt1.…` from the URL, checks the
  point with the core compiled to WebAssembly (about 150 kB gzipped) and shows the signer card,
  the point and the promises; nothing is sent anywhere (an optional, explicit check of a
  claimed domain's `tilo.json` aside). `voir-web/construire.sh` prints the wasm SHA-256.
- **App: Tilo points** (Network → Points): scan a point (`#pt1.…` from any host; the scanner
  takes an extra acceptance rule), signer card first, follow, create within the tier's quotas,
  renew, withdraw, post news, print a sticker or a poster as PNG (QR, signer, three-word
  fingerprint, dates, promises), check a claimed domain's `tilo.json`. Android App Links for
  `https://ga3dtech.github.io/Tilo/p…`: opening the app from a point lands on it, already
  followed, with the neighbourhood (5 km) offered pre-ticked; a fresh account is offered once
  to read a copied point code from the clipboard. Bridge: `app/rust/src/api/points.rs`.
- Remaining for points: replies, sealed envelopes and passage contacts, assembly sessions,
  community mailbox and gossip rooms (`docs/design/points-tilo.md` §17).
- **Incompatible wire change**: `Audience` gained `points`, so posts signed before this change
  no longer decode (0.7 is already incompatible with 0.6).

## 0.6 (in progress)

- **Personal node on the real network** (Raspberry Pi, PC at home): `noeud appairer` shows a QR
  code, the phone scans it (Me → Personal node) and hands over its identity and a copy of
  everything; then, at each sync round, the phone sends what changed and receives what the node
  collected from contacts while the phone slept. Guide: `docs/NOEUD_PERSO.md`; cross-compiling
  script and systemd service in `noeud/pi/`.
- **Signed device list**: contacts learn the addresses of your phone and your node through the
  normal sync and try both at once.
- **Sturdier QR scanning** in the app (QR only, torch, camera switch, explicit errors) and shorter
  invitations (compact network address `a1.…`; JSON addresses are still read).
- **The app catches up with the demo**: bottom navigation (Feed, Messages, Network, Me), direct
  messages, score and tiers, discussions / articles / votations, sponsorship (`par1…` QR code),
  hide / restrict, topics and neighbourhood (local only for now), main street and showcases,
  encrypted backup and restore, linked computers.
- **Visual identity**: a linden logo and app icon, and the arcaded market street (Bern, Murten,
  Thun, Aarberg) as the app's world: one house per person on the main street, their showcase in
  the shop window, a person's page as the inside of their shop, evening street in dark mode.
  Generated from one palette by `design/outils/generer.py`; guide in `design/IDENTITE.md`.
- **Sync journal** for testers, and an exploratory testing method: `docs/TESTS_EXPLORATOIRES.md`.
- Android release build: the crashing release lint (JDK 17) is skipped.
- **Incompatible wire change**: the sync response gains the device list (`Reponse::Contenu.appareils`);
  every device must run 0.6. Stored data is unchanged.

## 0.5

- Project renamed from **Tilleul** to **Tilo** (protocol identifiers `tilo/pilotage/0`,
  `tilo/liaison/0`, backup header `TILO-SAUVEGARDE-1`; older backups and device links are not compatible).
- All documentation and code comments in English; `AGENTS.md` and `docs/CONCEPT.md` added.
- Interface in six languages: French, Italian, German, Swiss German, English, Spanish.
- Every post announces its language; the feed has a language filter (default: all languages).
- Advanced publications — discussions, articles, votations — unlocked by experience score and
  limited per week.

## 0.4

- **Relay by close contacts**: a group post can be made relayable by its author; the relay then
  goes to all contacts of the person relaying (off by default).
- **Around me**: a post published only "within a radius" also circulates in the neighbourhood
  channel, like a hashtag; people subscribe with a radius, and the feed has a 📍 filter.
- **Main street**: showcases of contacts and neighbours; each person's page shows their shop
  (showcase) and current posts.
- **Direct messages**, signed, carried by the usual sync (tested on Iroh), never by a community relay.
- **Network**: map at 5 km precision, graph of links and sponsorships; exact position shared only
  with chosen family (level), revocable.
- **Topic explorer**: trending topics, preview without keeping anything, follow.
- **Experience score**: activity capped at 10 points a day, sponsor sanctions, 7-day block below −30;
  it enlarges the showcase (3 to 24 slots).
- **Encrypted backup** (Argon2id + ChaCha20-Poly1305): identity, contacts, showcase, messages,
  settings; restore on a new device with the same key.
- **Sturdier moderation**: no vote for a sponsor the author sponsors back (outside jury instead);
  sponsors lose points when their sponsee is sanctioned.
- **The app on a computer** ("linked device"): the browser shows a QR code with a one-time session
  key; the phone scans it (six-digit fingerprint to compare), chooses full or read-only access,
  30 days at most. Every computer action is a signed, numbered command (`noyau::pilotage`),
  verified and executed by the phone, which only sends back the display. Nothing is stored on the
  computer; revocable from the phone. Iroh transport `tilo/pilotage/0` (+ `tilo/liaison/0` to
  confirm), tested end to end (`noeud/tests/pilotage.rs`).

## 0.3

- **Signed per-recipient manifest**: on each exchange the author sends each contact the exact list
  of posts they may see; the rest is deleted on their side. Restrict, edit, suspend, remove from
  showcase and pausing the profile therefore also act on copies already received, relays included.
- **Global switch**: the whole profile paused in one gesture, then reactivated.
- **Edit / suspend / delete** a post; relays follow the new version.
- **Groups** Family, Work, Neighbours, Acquaintances, 3 levels each (2 includes 1), plus a radius
  in km. A group-only post is not relayable; a "within a radius" post stays within its radius even when relayed.
- **Public topics** (#rust…) to reach beyond acquaintances, opted into on both sides; "known online"
  contact suggestion.
- **Reports judged by sponsors** (keep, remove, suggest an edit); re-reporting an already judged
  post slows it down in the reporter's circle.
- **Demo**: 8 people, 13-step guided tour.
- Database v3: posts and contacts from earlier versions are wiped on first open (the account is kept).

## 0.2

- **Web demo** (`demo-web/`): virtual phones, a personal node and a community relay in the browser,
  with a guided tour, running the **real Rust core** compiled to WebAssembly; only network and time are simulated.
- **Refactored core**: pluggable storage (SQLite on mobile, memory in the browser), simulated clock,
  transport-independent sync protocol.
- **Signed relays**: a relayed post contains the original with its signature; at most 3 successive relays;
  "non-relayable" posts cannot be relayed.
- **Showcase and expiry**: posts disappear everywhere after 7 days, except the (at most 12) the author keeps
  in their showcase (signed list).
- **Chain of trust**: signed sponsorships travel in invitations.
- **Protection**: hide (stop downloading someone's posts) and restrict (send them nothing; they think you're inactive).
- **Personal node**: a second device with the same identity serves your posts while your phone sleeps.
- **Temporary persistence**: a relay can host a new member's posts for 7 days, then everything expires.

## 0.1

- First prototype: identity, signed posts, light media, SQLite storage, Iroh sync, Flutter app.
