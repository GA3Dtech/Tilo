# Personal node on a Raspberry Pi

A **personal node** (`noeud perso`) is a small always-on computer at home — a Raspberry Pi,
an old PC — that acts as a second device of yours:

- it **serves your posts** to your contacts while your phone sleeps;
- it **collects your contacts' posts and messages** while your phone sleeps, and hands them
  to your phone as soon as it wakes up.

Without it, two phones only exchange anything when both apps are open at the same time.

It carries **your identity** (same account key as your phone, its own network key), so only
pair it at home, on a device you own. One node per person: a household with two people runs
two nodes (two data folders on the same Pi works: see the end of this page).

## How it works

```
phone ──(pairing: QR code, once)──▶ node        identity + full copy
phone ◀─(every sync round)────────▶ node        my latest state ⇄ what the node collected
contacts ──(normal sync)──────────▶ phone or node, whichever is awake
```

- `noeud appairer` shows a QR code holding the node's address and a one-time secret. The phone
  scans it (app: Me → Personal node → Scan) and sends its identity and a snapshot over an
  encrypted Iroh connection to exactly that node.
- At each sync round (every 30 s while the app is open), the phone sends what changed
  (contacts, settings, its own posts and their states) and receives what the node collected.
  Everything received is verified exactly as in a normal sync (signatures, manifests).
- The phone publishes a **signed list of its devices** (phone + node). Contacts receive it with
  the normal sync and from then on try both devices; whichever answers first wins.

Protocol: ALPN `tilo/noeud-perso/1`; core logic in `noyau/src/appareils.rs`, network in
`noeud/src/lib.rs`, end-to-end test in `noeud/tests/noeud_perso.rs`.

## What you need

- A Raspberry Pi 3, 4, 5 or Zero 2 W with **Raspberry Pi OS Lite 64-bit** (a 32-bit OS works too,
  see below), connected to your home network, reachable over SSH.
- Nothing to open on the router: connections go through Iroh's public relays when a direct
  path is not possible.

## 1. Build the program

### Option A — on your PC (fast, recommended)

```bash
./noeud/pi/construire_pour_pi.sh
```

This cross-compiles `noeud` for the Pi with [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild)
(Zig is installed in a private Python virtual environment, nothing system-wide). For a 32-bit OS:
`CIBLE=armv7-unknown-linux-gnueabihf ./noeud/pi/construire_pour_pi.sh`.

Then copy the program and the two helper files to the Pi:

```bash
scp target/aarch64-unknown-linux-gnu/release/noeud noeud/pi/tilo-noeud.service noeud/pi/installer_sur_pi.sh pi@raspberrypi.local:
```

### Option B — on the Pi itself (slow: 20–60 minutes)

```bash
sudo apt install -y build-essential git
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
git clone https://github.com/GA3Dtech/Tilo.git && cd Tilo
cargo build --release -p noeud
cp target/release/noeud noeud/pi/tilo-noeud.service noeud/pi/installer_sur_pi.sh ~
```

## 2. Install and pair

On the Pi, in the folder where the three files are:

```bash
./installer_sur_pi.sh
```

The script installs `noeud` in `/usr/local/bin`, shows a **QR code in the terminal**, waits for
your phone, then installs and starts the `tilo-noeud` system service (restarts on boot).

On the phone: **Me → Personal node → Scan** and point at the terminal. The phone then shows a
**verification code**: pair only if it is exactly the one printed on the node's terminal
(a fake QR code would lead to someone else's node, which would receive your identity). If the terminal's QR code is
hard to scan, copy the `tilo-noeud1.…` text below it and use **Paste** in the app.

Check that it runs:

```bash
journalctl -u tilo-noeud -f
```

## 3. Try it

1. Both phones open, as before: publish, pull to refresh, the post arrives.
2. Close the app on phone A (or switch it off). Publish on phone B. Wait a minute.
3. Open the app on phone A only: B's post arrives — through A's node if A has one, or from B's
   node if B has one.

The best test is one node per person, so that each person's posts stay available.

## Two people, one Pi

Each person needs their own data folder and service. Pair the second one by hand:

```bash
noeud --dossier ~/tilo-2 appairer --sans-servir
sed "s/UTILISATEUR/$(id -un)/g; s#/tilo#/tilo-2#g" tilo-noeud.service | sudo tee /etc/systemd/system/tilo-noeud-2.service
sudo systemctl daemon-reload && sudo systemctl enable --now tilo-noeud-2
```

## Testing from a terminal (no phone)

```bash
# "Phone" account
cargo run -p noeud -- --dossier /tmp/tel creer --nom "Test" --lat 46.5 --lon 6.6
# "Node": shows its code, waits
cargo run -p noeud -- --dossier /tmp/pi appairer
# In another terminal: the "phone" pairs it
cargo run -p noeud -- --dossier /tmp/tel lier-noeud 'tilo-noeud1.…'
```

## Limits of the prototype

- The node's data, like the phone's, is **not encrypted at rest** yet (AGENTS.md §8).
- The node shares the phone's account key; per-device sub-keys are a planned improvement.
- A node only serves and collects; publishing from the node is not supported.
- Topics, neighbourhood and moderation channels are not on the real network yet, so the node
  does not carry them either.
- To reset a node: `sudo systemctl stop tilo-noeud && rm -rf ~/tilo`, then pair again.
