# Design: moderation by a random jury (P1-1)

Status: **validated by the owner (2026-12-12, all eight recommendations) and implemented** in
0.7 (`noyau/src/jury.rs`, `greffe.rs`, `courrier.rs`; simulation, demo and app use it;
deviations at the end). Builds on P0-3 (contexts), P0-4 (`Rencontre`:
the edges of the graph are twice-signed) and P0-5 (evidence bundles and `decisions` in sync;
the `Decision` defined here is what P0-5 counts).

## Problem

Reports are judged by the author's sponsors, often accomplices: in the simulation, with half
the sponsors colluding, 61 % of abuses go unpunished; a 5-person jury drawn at random at 2 hops
brings this to about 20 %. Today moderation exists **only in the simulation** (a god view,
`simulation::Dossier`); the core only has a local `sanctionner`. The jury must work device to
device, be verifiable by anyone, and not reveal the reporter to the author.

## Structures (new module `noyau/src/jury.rs`)

```rust
pub struct ContenuSignalement {               // context "tilo/signalement/1", signed by the reporter
    pub post: Post,                           // the root post, with the author's signature
    pub motif: Motif, pub precision: String,  // enum + ≤ 200 chars
    pub horodatage: u64,
}
pub struct Jure { pub cle: CleAuteur, pub chemin: [Rencontre; 2] }   // author—x, x—juror
pub struct DossierPublic {                    // what the author and everyone may see
    pub post: Post, pub motif: Motif, pub ouvert_le: u64,
    pub jury: Vec<Jure>,                      // 5 drawn + alternates actually used
    pub rang_max: [u8; 32],                   // highest draw rank among the jury (cut-off)
}
pub struct ContenuVerdict { pub dossier: [u8; 32], pub jure: CleAuteur,
    pub choix: Choix /* Maintenir | Retirer | Modifier(String ≤ 200) */, pub horodatage: u64 }
pub struct Verdict { contenu: ContenuVerdict, signature: Signature }  // "tilo/verdict/1"
pub struct Decision { pub dossier: DossierPublic, pub verdicts: Vec<Verdict>, pub issue: Choix }
```

Case id = `blake3("tilo/jury/1" ‖ root post id)`: one case per post (as today), and the
**draw seed is not chosen by the reporter**, so the reporter cannot grind for a friendly jury.

## Drawing the jury (on the reporter's device, the "clerk")

1. **Pool**: keys at exactly 2 hops from the author through `Rencontre`s (author—x—j), each with
   its two-edge proof, built from the P0-5 bundles the reporter holds (the author's, and those of
   the author's contacts). Sync gains an on-demand request `Demande.attestations_de` (≤ 16 keys)
   so a contact can hand over bundles of *its* contacts, enough to see 2 hops.
2. **Excluded**: the author and its direct met contacts; the author's sponsorship circle (its
   sponsors, its sponsees, and their sponsors and sponsees); the reporter and its sponsors and
   sponsees; keys whose observed tier is *On probation* or blocked; keys that already have 3 open
   cases.
3. **Draw**: rank = `blake3(seed ‖ key)`; the 5 lowest ranks are the jury, the next 4 the
   alternates. Majority: 3 identical choices.
4. **Too few eligible jurors**: fewer than 5 at 2 hops → widen to 3 hops (three-edge proofs);
   still fewer than 5 but at least 3 → jury of 3, majority 2; fewer than 3 → **no jury**: the post
   is hidden for the reporter only, nobody is sanctioned, and the app says so ("not enough
   independent people around this author to form a jury").

## Delivery without a central server: sealed mail along signed edges

The clerk knows a path to each juror (its proof edges plus its own contacts). It sends a
`Courrier`: an envelope with a **source route** (list of keys, each the contact of the previous
one, never through the author), the destination, and a **sealed** body (ephemeral X25519 +
ChaCha20-Poly1305 to the juror's key, converted from ed25519). Intermediaries see neither the
content nor the sender; they forward only envelopes received from a contact, at most
`COURRIER_PAR_CONTACT_JOUR` (8) per contact per day. Envelopes ride the normal sync
(`Reponse::Contenu.courrier`, ≤ 16 items, ≤ 32 KiB) and expire after 7 days. The sealed body
contains the signed `Signalement` and the `DossierPublic`. Verdicts come back the same way
(reversed route) to the clerk.

## Reporter anonymity

The `DossierPublic`, the verdicts and the `Decision` never contain the reporter's key. Jurors
receive the signed report (needed to refuse spam: ≤ `SIGNALEMENTS_PAR_SEMAINE` = 5 per reporter
seen by a juror), but their app does not display the reporter's name: only "reported by someone
who received this post". The clerk publishes the `Decision` after a random delay (0–12 h) and
also hands it to the jurors, who carry it too, so the first carrier does not betray the reporter.

## Decision, timeouts and effects

- Each juror has 72 h (`DELAI_JURE_MS`); silence or refusal → the clerk calls the next alternate.
  No majority after 7 days → case closed **not judged**: no `Decision`, no sanction.
- The clerk assembles the `Decision` once a majority agrees. **Anyone verifies it**: author
  signature on the post; seed; each juror's edge proofs; every juror rank ≤ `rang_max` and no more
  jurors than drawn + alternates used; verdict signatures under `tilo/verdict/1`; majority equals
  `issue`; verdicts dated within the case window; exclusions checked against the evidence the
  verifier holds.
- **Omission check**: if a verifier knows an eligible key with rank < `rang_max` that is not in the
  jury, the decision is *contested* and not applied by that verifier. The author may publish a
  signed `Contestation` with such a key and its proof; it voids the decision everywhere, and the
  case is drawn again once with the larger pool.
- Effects, applied by every receiver (P0-5): *Retirer* → the post and its relays are deleted
  even if the author's manifest still lists them; author −25, each sponsor −5. *Modifier* → the
  post stays hidden until replaced by an edit dated after the decision; author −10.
  *Maintenir* → nothing; a new report only hides the post for that reporter (as today).
- During examination the post is **hidden for the reporter only**, not suspended everywhere: a
  single report must not be able to silence anyone.

## Residual attacks

A group that holds most of an author's 2-hop neighbourhood still controls the jury. A modified
juror client can reveal the reporter's key to the author. Timing may let an author guess the
reporter in a very small community. Small isolated communities may get no jury. Jurors judge
content, not context; a juror can be wrong.

## Tests

Core: draw is deterministic and independent of the reporter; excluded circle never drawn;
3-hop widening and 3-juror fallback; no jury below 3; forged verdict (other context, other key,
outside the cut-off) rejects the decision; omission contest voids it; reporter key absent from
the bytes of `DossierPublic` and `Decision`; sealed body unreadable by intermediaries; route
through the author refused; courier quotas. Simulation (`simulation/src/tests.rs`): 60 people in
3 villages, 200 abusive posts by authors with 6 sponsors of whom half collude and always vote
*Maintenir*: impunity ≥ 50 % with the old sponsor vote, ≤ 25 % with the jury; timeout →
alternate; a decision reaches a contact of the author who never syncs with the clerk.

## Decisions for the owner

1. Jury of 5 at exactly 2 hops, majority 3; widen to 3 hops, then a jury of 3; below 3, no jury. Recommendation: yes.
2. Exclude the author's direct contacts and its sponsorship circle (2 levels), and the reporter's sponsors and sponsees. Recommendation: yes.
3. A report hides the post for the reporter only (no global suspension until a decision). Recommendation: yes; today a single report suspends a post everywhere, which is an easy silencing tool.
4. Jurors' devices hold the reporter's signed report (anti-spam) but never display who reported. Recommendation: yes.
5. Sealed mail with a source route along signed meetings, carried by the normal sync, until gossip rooms exist. Recommendation: yes.
6. Contacts may request bundles of their contacts' contacts (graph visible at 2 hops, ≤ 16 per sync), needed to draw a 2-hop jury. Recommendation: yes.
7. Timeouts: 72 h per juror, 7 days per case, then "not judged". Recommendation: yes.
8. Sanctions unchanged: −25 removal, −10 edit, −5 per sponsor. Recommendation: keep.

## Implementation plan (commits, after validation, after P0-4 and P0-5 step 2)

1. Core `jury.rs`: types, contexts, seed and draw, exclusions, limits; unit tests.
2. Core: `Decision` verification and effects in `integrer` (deletion, observed penalties), contest.
3. Core: sealed `Courrier` (X25519 conversion, ChaCha20-Poly1305), routes, quotas; sync fields
   `courrier`, `attestations_de`; CHANGELOG wire note.
4. Core `Compte`: `signaler`, `juger`, `cloturer` (timeouts, alternates), clerk state in settings.
5. Simulation: replace the god-view `Dossier` by the core jury; collusion scenario; demo tour step
   "Emma reports, a jury decides" updated; `demo-web/dist` rebuilt.
6. `noeud` CLI commands; bridge + Flutter screens (report, "you are a juror", decision), six languages.
7. Docs: THREAT_MODEL statuses, CONCEPT §2 ("judged by a jury of people around the author"), decision log.

## Implementation notes and deviations (0.7)

- Code: structures, graph, draw and verification in `noyau/src/jury.rs`; the device flows
  (report, convocation, verdict, alternates, publication, effects, contestation) in
  `noyau/src/greffe.rs`; sealing in `noyau/src/courrier.rs`. `Compte::entretenir_jury` runs after
  every sync. Simulation: `simulation/src/jury.rs` (views and journal),
  `simulation/src/tests_jury.rs` (with half the sponsors colluding and three more accomplices
  around each author: 93 % of abuses unpunished with the old sponsors' vote, 3 % with the jury).
- `Jure.chemin` is a list of 2 or 3 meetings (3-hop widening). `DossierPublic` also carries
  `taille` (5 or 3) and **`ecartes`**: the number of eligible keys ranked below the cut-off that
  the clerk set aside without naming them (the reporter's sponsors and sponsees, keys on
  probation or blocked in its eyes, keys it cannot reach without going through the author), at
  most 4. Without it an honest clerk's exclusion of the reporter's circle would look like an
  omission to every verifier; with it the reporter's circle is not revealed, at the price of a
  bounded leeway for a dishonest clerk.
- "Keys that already have 3 open cases" cannot be known by the clerk: a juror's device ignores
  a 4th convocation (and more than 5 reports per reporter per week); silence leads to an
  alternate after 72 h. A juror's refusal is silence.
- Majority is counted by outcome; edit requests with different wording count together and the
  decision carries the first one. A decision has no date field of its own: its date is the
  latest verdict of the majority.
- Verifiers drop a decision whose jurors they know to be the author's met contacts or in its
  sponsorship circle, and do not apply (but keep) a decision they consider contested.
- A valid `Contestation` (signed by the author) travels with the decision and voids it for
  every device that holds it; the automatic redraw "once with the larger pool" is **not
  implemented** yet.
- Mail: an envelope carries the post with its picture, so a response may carry 16 envelopes and
  up to 512 KiB (not 32 KiB). Envelopes stay in the outbox until they expire (7 days); requesters
  list the envelopes they already received (`Demande.courrier_recu`). The personal node forwards
  the phone's outbox but does not open mail addressed to its owner yet.
- A report hides the post for the reporter only, including when the post was already judged; the
  old "reported by a close contact" mark shown to the reporter's contacts is gone (it pointed at
  the reporter).
- Reasons: `Motif` = hate or contempt, harassment, scam, false information, violence, other, plus
  free text (≤ 200 characters).
