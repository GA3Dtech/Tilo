#!/usr/bin/env bash
# Builds the static Tilo point viewer into voir-web/dist/ (plain files, no application server).
# Prerequisites: as for the demo (wasm32-unknown-unknown target, wasm-bindgen-cli 0.2.130).
# Host dist/ at <tilo-domain>/p/ ; the payload stays in the URL fragment and never reaches the server.
# The SHA-256 of voir_web_bg.wasm is printed so it can be published in the release notes
# (reproducible build: anyone can rebuild and compare).
set -euo pipefail
cd "$(dirname "$0")/.."
CARGO_TARGET_DIR=target/wasm cargo build -p voir-web --lib --target wasm32-unknown-unknown --profile web
rm -rf voir-web/dist && mkdir -p voir-web/dist
wasm-bindgen --target web --no-typescript --out-dir voir-web/dist target/wasm/wasm32-unknown-unknown/web/voir_web.wasm
cp voir-web/index.html voir-web/dist/
cp demo-web/favicon.svg voir-web/dist/
echo "Viewer ready in voir-web/dist/ ($(du -h voir-web/dist/voir_web_bg.wasm | cut -f1) wasm, $(gzip -c voir-web/dist/voir_web_bg.wasm | wc -c) bytes gzipped)"
sha256sum voir-web/dist/voir_web_bg.wasm
