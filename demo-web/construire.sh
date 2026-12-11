#!/usr/bin/env bash
# Construit la démo web dans demo-web/dist/ (à servir telle quelle, sans serveur applicatif).
# Prérequis : cible wasm32-unknown-unknown (rustup target add wasm32-unknown-unknown)
#             et wasm-bindgen-cli à la même version que le crate (cargo install wasm-bindgen-cli --version 0.2.130).
# RUSTC peut pointer vers un autre compilateur qui a la cible (par ex. RUSTC=/usr/bin/rustc-1.97).
set -euo pipefail
cd "$(dirname "$0")/.."
CARGO_TARGET_DIR=target/wasm cargo build -p demo-web --target wasm32-unknown-unknown --profile web
rm -rf demo-web/dist && mkdir -p demo-web/dist
wasm-bindgen --target web --no-typescript --out-dir demo-web/dist target/wasm/wasm32-unknown-unknown/web/demo_web.wasm
cp demo-web/index.html demo-web/dist/
echo "Démo prête dans demo-web/dist/ — par exemple : python3 -m http.server -d demo-web/dist"
