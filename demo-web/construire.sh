#!/usr/bin/env bash
# Builds the web demo into demo-web/dist/ (to be served as-is, no application server).
# Prerequisites: the wasm32-unknown-unknown target (rustup target add wasm32-unknown-unknown)
#               and wasm-bindgen-cli at the same version as the crate (cargo install wasm-bindgen-cli --version 0.2.130).
# RUSTC may point to another compiler that has the target (e.g. RUSTC=/usr/bin/rustc-1.97).
set -euo pipefail
cd "$(dirname "$0")/.."
CARGO_TARGET_DIR=target/wasm cargo build -p demo-web --target wasm32-unknown-unknown --profile web
rm -rf demo-web/dist && mkdir -p demo-web/dist
wasm-bindgen --target web --no-typescript --out-dir demo-web/dist target/wasm/wasm32-unknown-unknown/web/demo_web.wasm
cp demo-web/index.html demo-web/favicon.svg demo-web/icone-192.png demo-web/rue-jour.svg demo-web/rue-soir.svg demo-web/dist/
echo "Demo ready in demo-web/dist/ — for example: python3 -m http.server -d demo-web/dist"
