# Adoption roadmap

Status: **validated by the owner (2026-12-12)**; points core, demo, web viewer and app exist (see `docs/design/points-tilo.md` §17). Product and protocol details are in
[`docs/design/points-tilo.md`](design/points-tilo.md); this document says **in which order** we
build and field-test them, what we print, how we measure without spying, and how it fits the
arcaded street.

## 1. The mechanism we are building for

From the owner's brainstorm, in four beats:

1. **A physical trigger**: a QR on an object, a shop window, a poster, a sign, an assembly screen.
2. **A useful first action that needs no contacts**: contact the seller, vote, read, "I saw the cat".
3. **A first link offered**: the person who put up the QR, plus the place or group the newcomer
   now follows. The feed is never empty.
4. **Contagion**: whoever shows a QR must have the app; whoever scans it installs it; neighbours
   relay up to three hops.

Every phase below is judged against one question: **does a stranger who scans this get
something useful in under a minute, without anybody's network address being exposed?**

## 2. Phase 0 — prerequisites (security first)

Public QR codes multiply the number of strangers who meet Tilo. Before the first poster:

| Item | Why it gates adoption |
|---|---|
| P0-1, P0-2 (sponsorship bugs and caps) | Points are gated by tiers; tiers must not be farmable |
| P0-3 signature contexts | Points, replies, ballots and presence tokens are new signed types |
| P0-4 ephemeral invitation / `Rencontre` | Passage contacts upgrade to real contacts only through it; a public QR must never be an `inv1` invitation |
| P1-4 QR contents and signer card | The anti fake-sticker rule applies to every scanned code |
| P1-2 votation integrity (result with ballot hashes) | Needed before any public question or assembly |

Exit criterion: `cargo test -p noyau -p simulation` green with the tests the security brief asks
for; the owner has validated `points-tilo.md`.

## 3. Phase 1 — five scenarios that need no commune and no partner

A poster or a sticker is enough; the tester is the author. Recommended first five:

| # | Scenario | Why it is first | Point kind |
|---|---|---|---|
| 1 | **Object for sale** (street, flea market, "free, help yourself") | the clearest *value without a network*; both sides leave with the app; 7-day expiry is natural | `Annonce` |
| 2 | **Lost pet or object** | emotional, widely relayed, finders install to answer | `Recherche` |
| 3 | **Consultative place question** (poster, market stall: "a bench here?") | people come back for the result and bring neighbours; shows the Swiss votation feature | `Question` |
| 4 | **Library of things** (sticker on the drill or ladder lent in the street) | every loan creates a link between neighbours; same tech as #1 | `Annonce { pret }` |
| 5 | **Book box** | a weekly ritual, a place that never empties; first test of a point channel | `Lieu::BoiteALivres` |

(The brainstorm's 2×2 matrix itself is not in the Markdown file; this choice follows its text:
"a poster or a sticker is enough". The building hall is the next candidate: it needs no partner
but needs closed places and face-to-face membership, so it opens phase 2.)

### What to build, in the project's order

| Layer | Phase 1 work (commits 1–17 of the implementation plan, minus channels where noted) |
|---|---|
| Core | points data model, `pt1` encoding, quotas and tier gates, replies and sealed envelopes, passage contacts, envelopes over normal sync, signer card |
| Demo | the street gets **market stalls** (listings), a **notice on the fountain** (lost pets), a **question under the linden**; a simulated scan shows the signer card; guided-tour steps |
| Web viewer | static `voir-web` page reading the URL fragment; hosted on the project's domain with `assetlinks.json` |
| App | scan `pt1`, signer card, create and print points (sticker A6 / poster A5 / A4), passage contacts, first launch on a point |
| Network | community mailbox in `noeud` (relay mode), run by the testers; envelopes over normal sync between contacts of contacts |

Book box (#5) needs a point channel; until gossip rooms exist (phase 2), its posts travel only
between people who are already contacts, plus the box's mailbox. That is acceptable for a test
with ~10 neighbours.

### Field-test protocol

Use the exploratory method of `docs/TESTS_EXPLORATOIRES.md`, one charter per scenario, for
example:

- *Explore selling an object to a stranger who does not have Tilo, with a printed sticker, to
  discover where the first minute breaks.*
- *Explore a fake sticker glued over a real listing, to discover whether scanners notice.*
- *Explore a lost-cat poster in a street with no mobile signal (inline point, offline scan).*

Each session ends with notes in `docs/exploration/` and the findings turned into tests.

## 4. Phase 2 — channels and the first partners

Prerequisite: real network for channels (AGENTS.md §8 step 4, iroh-gossip rooms), now one room
per point.

| Scenario | Partner | Extra work |
|---|---|---|
| Building hall (closed place) | none | closed `Lieu`, member list signed by the initiator, admission face to face |
| Shop window, evening unsold goods | one shopkeeper | `Vitrine` channel, daily caps, 2 km alert radius |
| Farmers' market, producer's basket | one producer | reservations by passage message |
| Independent journalist | none (the journalist is the author) | `Article` point, body by reference, `miroir` on the journalist's own site |
| Village fete, wedding album | the organiser / hosts | `Lieu::Evenement`, lost and found, rides home; album kept in the showcase |
| Village car-sharing | none | route channel + passage messages |

## 5. Phase 3 — assemblies and the outdoors

| Scenario | Partner | Extra work |
|---|---|---|
| Assembly votation | an association | rotating QR, session device, headcount cross-check, optional roll, result with ballot hashes |
| Trail, lake, mountain hut | hut warden or sign owner | open `Lieu::Sentier`/`Cabane`, offline-friendly inline descriptor, photos by reference |
| Junior sports club | a club | closed `Lieu::Club` |
| Village treasure hunt, photo contest, neighbourhood memory | school, tourist office, local history society | chains of points, closing question, article points on buildings |

## 6. Phase 4 — communes

Prerequisite: encryption at rest and blind relays (P1-3: *no commune hosts a relay before
that*), institutional verification shipped.

| Scenario | Extra work |
|---|---|
| Public pillar (water cuts, snow clearing, opening hours) | `tilo.json` guide for communes, `Lieu::Pilier`, `miroir` on the commune website |
| Newcomers' welcome kit | a printed sheet of the commune's points (pillar, local societies, neighbourhood) |
| Care home, crèche | closed places only, consent process, after encryption at rest |

## 7. Printable material

Generated by a script next to `design/outils/generer.py` (same palette, Fraunces for titles,
Instrument Sans for text), one SVG/PDF per format, per language. The app produces the
personalised versions (QR + title + signer) from the same templates.

| Template | Size | Content |
|---|---|---|
| Object sticker | 50 × 70 mm | QR, short title, price, signer name + three-word fingerprint, linden mark, one promise line |
| Listing / lost pet poster | A5, A4 | photo area (printed photo, not in the QR), title, QR, signer card text, three promises, "no app needed to look" |
| Question poster | A4, A3 | question and options in large type, "consultative" badge, closing date, QR |
| Shop window sticker | 100 × 100 mm, inside the glass | shop name painted-sign style, QR, fingerprint, opening hours |
| Place plate | A6 weatherproof | place name, QR, fingerprint (book box, trail sign, hut, hall) |
| Assembly screen | 16:9 full screen | question, rotating QR, countdown ring, ballots received / headcount |
| Flyer for the whole idea | A6 | the street drawing, the three promises in six languages, a QR to the web demo |

Every printed QR shows, in text under it: **the signer's name and three-word fingerprint**, and
"Signed on <date> · expires <date>". This is the human half of the anti fake-sticker rule.

### The three promises (and the call to action)

| | Promise 1 | Promise 2 | Promise 3 | Call to action |
|---|---|---|---|---|
| fr | Pas de publicité. | Vos données restent sur votre téléphone. | Des publications qui s'effacent après 7 jours. | Scannez pour voir, sans rien installer. |
| it | Nessuna pubblicità. | I tuoi dati restano sul tuo telefono. | Post che svaniscono dopo 7 giorni. | Scansiona per vedere, senza installare nulla. |
| de | Keine Werbung. | Deine Daten bleiben auf deinem Handy. | Beiträge, die nach 7 Tagen verblassen. | Scannen und ansehen, ohne etwas zu installieren. |
| gsw | Kei Wärbig. | Dini Date bliibed uf dim Handy. | Biiträg, wo nach 7 Täg verblassed. | Scanne und luege, ohni öppis z installiere. |
| en | No ads. | Your data stays on your phone. | Posts that fade after 7 days. | Scan to look, nothing to install. |
| es | Sin publicidad. | Tus datos se quedan en tu teléfono. | Publicaciones que se borran a los 7 días. | Escanea para ver, sin instalar nada. |

French is the reference (formal *vous*, as in the app); the others follow the app's informal tone.
Native speakers polish them with the rest of the it/de/gsw/es review (AGENTS.md §8 step 11).
The texts go into the template script and into `app/lib/i18n.dart` / `demo-web/src/i18n/`
when the poster export is built.

## 8. Measuring success without central analytics

Tilo has no server to count anything, and we do not add one. What we can measure honestly:

| Measure | How | Who sees it |
|---|---|---|
| Replies per point (contacts, "seen", ballots) | counted on the author's phone (ballots are already counted) | the author only |
| Passage contacts that became real contacts | local count of `Rencontre` upgrades from a passage | the author / the tester |
| Did the first minute work? | observed in field sessions (stopwatch, notes), exploratory charters | the test team |
| "How did you arrive?" | optional question at first launch, answer kept **on the phone** | the person; a tester may share it by hand |
| Voluntary tester report | a "share my test report" button that exports local counters as text (no keys, no names), sent by the tester themselves | the project, per tester, by consent |
| Installs | store console aggregates (Google Play, F-Droid have no per-user data) | the project |
| Points still alive after a week | walk the street: are the stickers still there, re-signed, answered? | the test team |

What we never do: no follower or scan counts for anyone (not even privately for a shop: it
would turn shop windows into reach metrics), no web-server logs read for scans (the payload is in
the fragment anyway), no tracking pixel, no install referrer.

Success for phase 1, per test street (about 50–100 households): at least one listing and one
lost/found poster answered by someone who installed from the QR; a place question with 20+
ballots; at least 5 passage contacts that became real contacts within 30 days; no fake-sticker
session where the scanner did not see the "different signer" warning.

## 9. How it fits the arcaded street

Points are not a new screen: they are **things in the street** of `design/IDENTITE.md`.

| In the street | Point | Notes |
|---|---|---|
| A shop's window under its arch | `Vitrine` | the shop's point *is* its window: scanning the sticker opens the shop, as stepping in from the arcade |
| Market stalls set up under the arcades | `Annonce` (listings, things to lend) | stalls appear for 7 days and are packed away by themselves |
| Notices pinned at the fountain | `Recherche` (lost / found), neighbourhood news | the fountain is already the neighbourhood |
| The public pillar in the street (*Litfasssäule*) | `Lieu::Pilier` (commune) | the only element with the "verified via" plaque |
| A question under the linden | `Question`, `Assemblee` | the linden is the place of votations (*Gerichtslinde*) |
| A house's stairwell door | `Lieu::Immeuble` (closed) | a door, not a window: members only |
| A cellar hatch (*Kellerhals*) | `Article` | the cellars hold articles and events |
| Bunting and lanterns across the street | `Lieu::Evenement` | appears for the fete, gone a week later |
| The yellow hiking signpost where the street opens to the Alps | `Lieu::Sentier`, `Cabane` | yellow is already the blossom accent of the palette |
| A small wooden box by a door | `Lieu::BoiteALivres` | |

The printed material reuses the same drawings: a listing sticker shows a stall, a shop sticker an
arch, a question poster the linden. A newcomer who installs from a sticker sees the same drawing
in the app: the poster and the screen are the same street.

## 10. Order of work, summarised

1. Phase 0 security items (brief P0-1…P0-4, P1-2, P1-4).
2. Points core (commits 1–10 of the implementation plan in `points-tilo.md`).
3. Simulation scenarios and demo street elements (11–12), web viewer (13).
4. App screens and poster export (14–17), community mailbox (18).
5. **Phase 1 field tests** with the five scenarios; findings become tests.
6. Gossip rooms per point (19) → phase 2 partners.
7. Assembly sessions (20) → phase 3.
8. Encryption at rest, blind relays, institution guide → phase 4 with a commune.
