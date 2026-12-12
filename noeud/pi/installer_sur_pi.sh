#!/usr/bin/env bash
# Run ON the Raspberry Pi, in the folder where you copied `noeud`, `tilo-noeud.service`
# and this script. It installs the program, pairs the node with your phone (QR code in
# the terminal), then starts it as a service that restarts on boot.
set -euo pipefail
cd "$(dirname "$0")"
UTILISATEUR="$(id -un)"
DOSSIER="$HOME/tilo"

sudo install -m 755 noeud /usr/local/bin/noeud
mkdir -p "$DOSSIER"

if [ ! -f "$DOSSIER/telephones" ]; then
    echo "Pairing: in the Tilo app, open Me → Personal node → Scan, and point at the code below."
    noeud --dossier "$DOSSIER" appairer --sans-servir
fi
if [ ! -f "$DOSSIER/telephones" ]; then
    echo "Not paired: run this script again." >&2
    exit 1
fi

sed "s/UTILISATEUR/$UTILISATEUR/g" tilo-noeud.service | sudo tee /etc/systemd/system/tilo-noeud.service >/dev/null
sudo systemctl daemon-reload
sudo systemctl enable --now tilo-noeud
echo
echo "The personal node is running. Logs: journalctl -u tilo-noeud -f"
