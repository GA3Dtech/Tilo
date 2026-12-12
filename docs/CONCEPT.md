# Tilo — concept

This document is the product compass. Code changes that contradict it should either be
rejected or come with an update of this document (and a line in the decision log of
[AGENTS.md](../AGENTS.md)).

## 1. What Tilo is

A social network for **real people who actually know each other**, organised around the
places where they live. It is meant to feel like the square under the linden tree in a
village: you meet, you chat, news passes from hand to hand.

- **Real names, real meetings.** You add someone by meeting them face to face: one shows a
  short-lived QR code (10 minutes), the other scans it, both screens show the same 4 digits, and
  the meeting is **signed by both phones** at that moment. "Met in person" means this signed
  meeting, nothing else; only met people can vouch for each other. Online-only contacts
  (a topic, or an online invitation sent by message) exist but are marked as such until you meet.
  Public QR codes (shops, places) never carry anyone's personal network address.
- **Peer to peer.** No central server, no company holding the data. Phones sync with each
  other; a personal node (e.g. a Raspberry Pi) or a community relay can help when phones sleep.
- **Light and current.** Short posts, light media, automatic expiry after 7 days. What you want
  to keep goes in your showcase, whose size depends on your experience.
- **People are the algorithm.** No ranking, no ads. A post travels further only because real
  people chose to relay it.
- **You keep control.** Audience per post (groups, levels, radius, topics), edit/suspend/delete
  that also apply to copies already received, a global pause switch, hide and restrict.

## 2. Core principle: *you can do more when you do well*

Capacity is **earned through careful participation** and **lost through abuse**.

- The experience score grows with steady activity (capped per day, so regularity counts more
  than volume), with sponsoring and being sponsored.
- It drops when your posts are removed after a report judged by a **jury of people drawn at
  random around you** (two meetings away, never your close contacts, your sponsors or the
  reporter's), and sponsors share responsibility for the people they vouch for. A report hides a
  post only for the person who reported it: one report never silences anyone.
- **Your tier is checked by the people who receive you.** Your score on your own phone is for
  your eyes; each contact computes your tier from signed evidence they can check themselves
  (meetings signed by both people, sponsorships, the activity they saw, jury decisions) and
  refuses a discussion, article or votation your tier or weekly quota does not allow. Each may
  see a slightly different tier: that is intended.
- Below −30 the account is blocked for 7 days, then starts again from zero.
- Every *more* in Tilo — showcase slots, advanced publications, how many of them — is tied to
  the score tier. Nothing is for sale.

| Tier (points)            | Showcase | Discussions | Articles | Votations |
|--------------------------|---------:|-------------|----------|-----------|
| On probation (< 0)       | 3        | —           | —        | —         |
| Sprout (0–19)            | 6        | —           | —        | —         |
| Young linden (20–99)     | 12       | 2 / week    | —        | —         |
| Linden (100–299)         | 18       | 4 / week    | 1 / week | 1 / week, 1 open at a time |
| Great linden (≥ 300)     | 24       | 6 / week    | 2 / week | 2 / week, 2 open at a time |

Quotas are counted over a rolling 7-day window. Losing a tier immediately removes the
corresponding rights for new publications; what is already published stays.

The aim of the quotas is not to frustrate but to make these formats **deliberate**: a
discussion, an article or a votation should be something you thought about, not noise.

## 3. Publication types

### Post (everyone)
Up to 500 characters, one light picture or short GIF, 7-day life unless kept in the showcase.
Can be relayed (if the author allows it), edited, suspended, deleted.

### Discussion — *replacement for Reddit threads* (Young linden and above)
A question or a topic opened to an audience (groups, radius or public topic). People who can
see it reply with short replies (500 characters) attached to the thread; the thread shows the
replies in order. Replies follow the discussion's audience and lifetime. To keep threads
readable, a person can post at most 10 replies per discussion.

### Article — *replacement for Substack* (Linden and above)
Long-form text: a title (≤ 120 characters) and a body (≤ 20 000 characters), one picture.
Articles live 30 days instead of 7 (and longer if kept in the showcase), can be relayed like
posts, and are the natural place for local journalism, associations, craftspeople.

### Votation — *a very Swiss feature* (Linden and above)
Ask **a question to a group of your choice** (a group/level, a radius, a topic): 2 to 5 options,
a closing date between 1 and 14 days. Each person in the audience may cast one signed vote;
votes are sent to the author, who can change nothing (each ballot is signed by its voter),
and the author passes all ballots on to the audience. While the votation is open only the
number of voters is shown; the count per option appears once it closes, so nobody follows
the crowd. A vote cannot be changed, and the author votes like everyone else, once.
Votations are not relayable and cannot be edited: the question is for the group the author chose.

## 4. Languages

- The interface is available in **French, Italian, German, Swiss German (Schwiizerdütsch),
  English and Spanish**, switchable at any time.
- **Every publication announces its language** (defaulting to the interface language).
- The feed has a **language filter**: by default all languages are shown; people who only want
  some languages can configure it. Publications from older versions without a language are
  always shown.

## 5. Privacy and safety commitments

- Only a 5 km zone is stored for location; exact position only for chosen family, revocable.
- Restricting someone makes your posts vanish from their device, relays included.
- Direct messages between contacts never pass through a community relay; first contacts from a
  public point may, sealed (only the point's author can open them; the relay sees the recipient
  key, the point, the size and the time). These *passage contacts* are labelled as strangers,
  limited to 10 short messages a week each way, and erased after 30 days unless the two people
  meet in person.
- A linked computer stores nothing; every action is a signed command executed by the phone.

## 6. Out of scope (on purpose)

Advertising, follower counts, likes as a public metric, infinite scroll ranking, paid boosts,
anonymous accounts.
