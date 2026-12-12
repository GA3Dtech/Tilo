# Exploratory testing

Automated tests (`cargo test`) check the rules we thought of. **Exploratory tests** look for what
we did not think of: real phones, real networks, real people, real mistakes. They are short,
focused sessions where a tester learns the product, designs tests and runs them at the same time,
and writes down what they find.

This page is the method; the session notes go in [`docs/exploration/`](exploration/).

## How a session works

1. **Pick a charter** from the list below (or write a new one): *Explore <area> with <resources>
   to discover <kind of problem>*.
2. **Time-box it**: 30 to 60 minutes, phone notifications off, nothing else.
3. **Take notes as you go** in a copy of [`exploration/MODELE_SESSION.md`](exploration/MODELE_SESSION.md),
   named `exploration/YYYY-MM-DD-short-title.md`: what you tried, what you saw, questions, ideas.
   Screenshots and screen recordings are welcome (keep them small, or link them).
4. **Record each problem** as a GitHub issue (template "Exploratory finding"), with the steps,
   what you expected, what happened, and the **sync journal** (app: Me → Sync journal → Copy).
5. **Debrief** (10 minutes, ideally with someone else): what did we learn, which charters come
   next, which automated test should we add so it never comes back?

A good finding is turned into an automated test: a unit test in `noyau`, a scenario in
`simulation`, or an end-to-end test in `noeud/tests` (see AGENTS.md §6).

## Tools

- **Two (or more) Android phones** with the release APK (`cd app && flutter build apk --release`).
- **The sync journal** in the app: what each sync round did, per contact and device, with errors.
- **The web demo** (`python3 -m http.server 8765 -d demo-web/dist`) to compare with the intended
  behaviour, and to explore the features the app does not have yet.
- **The `noeud` command line** to play an extra person or a personal node from a PC:
  `cargo run -p noeud -- --dossier /tmp/x creer|rencontrer|scanner|invitation|ajouter|publier|fil|servir|appairer|lier-noeud`.
- **A personal node** on a Raspberry Pi: [NOEUD_PERSO.md](NOEUD_PERSO.md).
- `adb logcat` while the phone is plugged in, to catch crashes.

## Heuristics (things worth trying everywhere)

- **Interrupt**: kill the app, switch to airplane mode, lock the phone, in the middle of an action.
- **Timing**: one phone off for a minute, an hour, a day; both off; the node off.
- **Order**: do things in an unusual order (delete before the other side synced, edit twice quickly…).
- **Limits**: 0, 1, the maximum, one more than the maximum (500 characters, 5 options, quotas…).
- **Languages**: switch the interface language in the middle of a flow; post in one language,
  filter in another; Swiss German everywhere.
- **People**: someone who does not read instructions; someone in a hurry; someone suspicious.
- **Privacy**: can anyone see something they should not — after a restriction, a pause, a
  deletion, a change of group?

## Charters

Status: ☐ to do · ◐ in progress · ☑ done (link to the session notes).

### Meeting and contacts
- ☐ Explore **adding each other face to face** (QR scan, paste, bad light, screen brightness,
  cracked screen, old phone) to discover when adding a contact fails or is confusing.
- ☐ Explore **the signed meeting** (one scan online; two scans in airplane mode, then sync; a
  code older than 10 minutes; one code shown to a table of 5; digits that do not match; a
  screenshot of the code sent to someone far away) to discover when "met" is wrong or unclear.
- ☐ Explore **groups and levels** with three contacts to discover surprises in who sees what.

### Synchronisation
- ☐ Explore **sync between two phones** while switching networks (home Wi-Fi, 4G, airplane mode,
  another Wi-Fi) to discover delays, lost posts or duplicates.
- ☐ Explore **edit / suspend / delete / pause** propagation when the other phone is off at the time,
  to discover posts that should have disappeared and did not (or the reverse).
- ☐ Explore **restricting and hiding** a contact to discover leaks of content.
- ☐ Explore **long absence** (one phone off for 1, 3, 8 days) to discover expiry problems.

### Personal node
- ☐ Explore **pairing a Raspberry Pi** following only NOEUD_PERSO.md to discover missing steps.
- ☐ Explore **one phone off, the other publishing**, with zero, one and two nodes, to discover
  when posts do not arrive.
- ☐ Explore **the node going down** (unplugged, reboot, network cut) to discover what the phones
  show and whether they recover.

### Publications
- ☐ Explore **pictures and GIFs** (huge photos, panoramas, screenshots, animated GIFs) to discover
  crashes, slowness or ugly results.
- ☐ Explore **languages** (interface and post language, feed filter) to discover untranslated or
  wrong text.
- ☐ Explore **discussions, articles and votations** at each score tier, to discover unclear locks,
  quotas or results. *(Web demo until the app has them.)*

### Robustness
- ☐ Explore **reinstalling the app** and restoring a backup to discover data loss.
- ☐ Explore **a wrong date/time** on one phone to discover sync or expiry problems.

## Session notes so far

| Date | Charter | Tester | Notes | Issues |
|---|---|---|---|---|
| 2026-12-11 | First test on two Android phones: sync, publish, delete, suspend | Project owner + one tester | Works; QR camera scan failed (fixed: sturdier scanner); sync only when both phones are on (→ personal node) | — |
