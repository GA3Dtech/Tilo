# Design: a score others can verify (P0-5)

Status: **validated by the owner (2026-12-12, all six recommendations) and implemented** in 0.7
(`noyau/src/attestations.rs`, `score.rs` observed score, `controle.rs` rejections, sync fields in
`synchro.rs`; deviations at the end). Builds on P0-2 (sponsorship caps and dense-ring
weight), P0-3 (contexts), P0-4 (`Rencontre`, sponsorships bound to a `Rencontre`, see
`preuve-de-rencontre.md`) and P1-1 (`Decision`, see `jury.md`).

## Principle: the receiver decides

Today the score is a setting on the author's own device (`score.rs`); a modified client gives
itself any tier and never applies `sanctionner`. From now on, **a device accepts an advanced
publication (discussion, article, votation) only if it can itself verify, from signed evidence
it holds, that the author has the required tier and quota**. The local score stays for the
person's own screen (activity points, history); it no longer grants anything to anyone else.
Each receiver may therefore see a slightly different tier: that is intended.

## Observed score, computed by receiver R for author X

**Anchored** evidence: the other signer is R itself or one of R's contacts with whom R holds a
valid `Rencontre` (R's proven meetings). Everything else is unanchored and weighs little, so a
ring of keys that met only each other cannot lift itself in the eyes of outsiders.

| Source (all signed) | Points | Cap |
|---|---|---|
| Distinct people X met (`Rencontre`), anchored | +6 each | 60 |
| Distinct people X met, unanchored | +2 each | 20 |
| Sponsorships received (bound to a `Rencontre`), anchored sponsor | +10 × P0-2 dense-ring weight | P0-2: 3 counted per 30 days (by signed date) |
| Sponsorships received, unanchored sponsor | +3 × weight | 9 in total |
| Seniority: full weeks since X's oldest **anchored** `Rencontre` or sponsorship | +1 / week | 52 |
| Observed activity: distinct days on which R received a *fresh* post from X (signed date within 24 h of R's reception clock), last 90 days | +2 / day | 40 |
| Each valid `Decision` against X: post removed / edit required | −25 / −10 | — |
| Each valid `Decision` against a sponsee of X (sponsorship held by R) | −5 | — |

Tiers keep the thresholds of `Palier` (20 / 100 / 300). Constants go in `score.rs` (rules) and
`limites.rs` (sizes). **Observed block**: if the observed score is below `SEUIL_BLOCAGE` because
of a `Decision` less than 7 days old, R rejects *every* post of X dated in that window.

Calibration (to re-check in the simulation): an honest person after 3 months (15 people met of
whom 4 are R's contacts, 3 sponsors of whom 2 known to R, R saw 20+ active days) ≈ 120 →
*Linden*. A ring of 21 keys with one real meeting with R's contact, posting daily: ≈ 79 after
30 days (*Young linden*), ≈ 87 after 3 months; *Linden* only after about a year of daily real
activity under R's eyes.

## How evidence travels (sync, bounded)

- `Reponse::Contenu` gains `attestations: Option<Attestations>`: the author's own `Rencontre`s
  (≤ `ATTESTATIONS_RENCONTRES_MAX` = 64: the 16 oldest + 48 most recent) and sponsorships
  received with their `Rencontre`s (≤ 32), ≤ `ATTESTATIONS_MAX_OCTETS` = 24 KiB. Each element is
  self-signed, the bundle is not. `Demande` gains `attestations_connues: [u8; 32]` (hash of the
  bundle R holds) so it is resent only when it changed. The author may omit evidence; that only
  lowers its own tier.
- `Reponse::Contenu` gains `decisions: Vec<Decision>` (≤ 32 per response, ≤ 90 days old):
  decisions about the author **and about the author's contacts**, from whoever holds them.
  The subject of a decision is never the only carrier, since it would drop it. `Demande` gains
  `decisions_connues: Vec<[u8; 8]>` (short ids) to avoid resending.
- Relays and topics: when a device relays an advanced publication from a non-contact, the
  response carries that root author's `Attestations` (`attestations_tiers`, ≤ 4 per response).
  Without evidence, the publication is rejected.
- R's personal node runs the same code with the same contacts, so it reaches the same verdicts;
  its `Collecte` is re-verified by the phone anyway.

## What `Compte::integrer` rejects (counted in `Bilan.rejetes`)

For each received post whose root has `genre.avance() == Some(g)`:
1. observed tier of the root author `< Palier::deverrouille(g)`;
2. quota: R already holds `≥ palier.quota_hebdo(g)` publications of kind `g` by that author
   dated in the last 7 days (an edit replaces, it does not count twice); for votations, more
   than `votations_ouvertes_max` open at once;
3. signed date more than 10 minutes in the future;
4. author under an observed block (any kind of post, not only advanced ones).
`Bilan` also gains `rejetes_palier` for the sync journal. Already held publications are not
removed when a tier drops (CONCEPT §2: "what is already published stays").
Optional feedback: R's next `Demande` lists the ids it refused for tier reasons, so the author's
app can say "not accepted by 3 contacts" instead of failing silently.

## What is verifiable and what is not

| Verifiable by any receiver | Not verifiable |
|---|---|
| Who met whom (two signatures), who sponsored whom | Whether two keys are two people |
| Sponsorship caps by signed date, dense-ring weight | Real dates between colluding signers |
| Age of anchored evidence (anchored signer is trusted) | Activity seen by others |
| Activity R saw itself | The author's global quota across disjoint audiences |
| Jury decisions (`Decision`: draw + signed verdicts) | Fairness of a verdict |

## Residual attacks

- **Patient sybils**: real activity for months in front of real people eventually counts; this is
  accepted (it is "doing well", slowly).
- **Split audiences**: an author can exceed a weekly quota by sending different articles to
  disjoint audiences; each receiver sees a legal quota.
- **Evidence omission** lowers one's own tier only; **decision omission** is countered by other
  carriers, but an isolated receiver may miss a decision for a while.
- **Anchoring a sybil**: a single honest contact who meets a sybil gives it +6 for that contact's
  friends only, and P0-2 limits sponsorship gains.

## Performance

Signatures in a bundle are verified once on receipt (≈ 100 × 50 µs) and stored verified; the
observed tier is cached per author and recomputed when its evidence, a relevant decision or the
day changes. Storage ≤ 24 KiB × contacts (≈ 7 MB for 300 contacts), fine on a Pi.

## Tests

Core: author with forged local score (`regler_points_simulation(500)`) but no evidence → article
rejected, `rejetes` + 1; same author with enough anchored evidence → accepted; quota exceeded →
4th discussion rejected; unanchored sponsorships capped at 9; seniority ignores unanchored
evidence; future-dated post rejected; block: decision −25 twice → every post rejected 7 days,
accepted after; bundle over limits truncated/refused; relay of an article without
`attestations_tiers` rejected. Simulation: the P0-2 ring of 21 keys plus one real meeting —
no honest observer sees *Linden* within 30 days; an honest regular user reaches *Linden* within
3 months for most of their contacts; decision about X reaches a contact of X who never syncs
with the jury.

## Decisions for the owner

1. Advanced publications are accepted only on receiver-verified tier; the local score becomes display-only. Recommendation: yes.
2. The point table above (anchored vs unanchored weights, caps, seniority, observed activity). Recommendation: adopt as a starting point, tune with the simulation.
3. Share each person's meetings and sponsorships with their contacts (social-graph exposure to 1 hop). Recommendation: yes, bounded to 64 meetings; it is the price of verifiability.
4. Observed blocks reject all posts of a blocked author, not only advanced ones. Recommendation: yes.
5. Receivers tell the author which publications they refused for tier reasons. Recommendation: yes (better UX, no privacy cost beyond what the author already knows).
6. Relays/topics of advanced publications from non-contacts require the root author's evidence bundle, otherwise rejected. Recommendation: yes.

## Implementation plan (commits, after validation, after P0-4 and the `Decision` type of P1-1)

1. Core `score.rs`: `ScoreObserve`, `Compte::palier_observe(cle)`, anchoring, point table,
   constants; unit tests with hand-built evidence.
2. Core: `Attestations` type, storage per contact, verification once, limits in `limites.rs`.
3. Core `synchro.rs`: `attestations`, `decisions`, `attestations_tiers` in `Reponse`;
   `attestations_connues`, `decisions_connues`, refused ids in `Demande`; CHANGELOG wire note.
4. Core `compte.rs`: rejections in `integrer`, `Bilan.rejetes_palier`, observed blocks; tests.
5. Simulation: ring-of-21 scenario and honest-user scenario; demo shows "seen by X as …";
   `demo-web/dist` rebuilt; guided tour checked.
6. Bridge + Flutter: score screen explains local vs observed, "not accepted by N contacts".
7. Docs: THREAT_MODEL statuses, CONCEPT §2 (tiers are checked by the people who receive),
   decision log.

## Implementation notes and deviations (0.7)

- Code: bundles and observed activity in `noyau/src/attestations.rs`; the point table in
  `ScoreObserve::calculer` (`score.rs`, constants there, sizes in `limites.rs`); what
  `integrer` refuses in `noyau/src/controle.rs`. Calibration checked in the simulation
  (`simulation/src/tests_jury.rs`): the ring of 21 keys with one real meeting stays at 79 points
  (*Young linden*) after 30 days; an honest regular user is seen as *Linden* by all 15 of their
  contacts after 3 months.
- **Block window**: from the first of the latest decisions to 7 days after the last one; posts
  signed inside it stay refused even when received later, posts signed after are accepted again.
- **Refusal feedback** goes both ways in the pull-based sync: the requester lists the ids it
  refused in `Demande.refuses` (not resent for a day), and tells the author through its own
  response (`Reponse::Contenu.refus`) when the author syncs back, since answering a request
  cannot write to the answering device.
- `attestations_tiers` carries both the roots of relayed advanced publications (≤ 4) and the
  bundles asked with `attestations_de` (≤ 16), at most 20 per response. A third-party bundle is
  kept only if its author is the root of a post in the same response or appears in my graph.
  Topic channels carry the author's bundle in `PublicationSujet.attestations`.
- An author's meetings known to me are their own bundle plus our own meeting; meetings found
  only in other people's bundles are not counted for them.
- The author's app keeps its local gate (`peut_publier`) as a hint, so an honest user is not
  invited to publish what most contacts would refuse; it grants nothing to anyone.
- The observed tier is recomputed on each use (no cache yet); fine for the village sizes tested.
- Storage: bundles, activity, decisions and refusals live in settings (`attest:`, `activite:`,
  `decision:`, `refuse:`…), so the SQLite schema is unchanged; the personal node merges them
  instead of overwriting them with the phone's copy.
- Simulation and demo only: `Compte::regler_historique_simulation` gives a person a history in
  one receiver's eyes (as `regler_points_simulation` does for the local score); it only changes
  what that device accepts.
