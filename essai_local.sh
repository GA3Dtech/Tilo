#!/usr/bin/env bash
# Démonstration sur une seule machine : Alice et Bob s'ajoutent et échangent des posts.
# Usage : ./essai_local.sh [photo.jpg] [animation.gif]
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release -q -p noeud
N=./target/release/noeud
D=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$D"' EXIT

$N --dossier "$D/alice" creer --nom "Alice Martin" --lat 46.5221 --lon 6.6328
$N --dossier "$D/bob" creer --nom "Bob Favre" --lat 46.5100 --lon 6.6200

INV_A=$($N --dossier "$D/alice" --local --port 7001 invitation | tail -1)
INV_B=$($N --dossier "$D/bob" --local --port 7002 invitation | tail -1)
$N --dossier "$D/alice" ajouter "$INV_B"
$N --dossier "$D/bob" ajouter "$INV_A"

$N --dossier "$D/alice" publier "Qui peut me prêter une perceuse ce week-end ?"
$N --dossier "$D/alice" publier "Réunion d'équipe demain à 8 h" --non-relayable
[ -n "${1:-}" ] && $N --dossier "$D/alice" publier "Une photo" --fichier "$1"
[ -n "${2:-}" ] && $N --dossier "$D/alice" publier "Une animation" --fichier "$2"

$N --dossier "$D/alice" --local --port 7001 servir --intervalle 3600 &
sleep 5
$N --dossier "$D/bob" --local --port 7002 synchroniser
echo; echo "=== Fil de Bob ==="; $N --dossier "$D/bob" fil
