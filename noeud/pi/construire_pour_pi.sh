#!/usr/bin/env bash
# Cross-compiles the `noeud` program for a Raspberry Pi (64-bit Raspberry Pi OS) from a
# Linux PC, without Docker: cargo-zigbuild uses Zig as the C cross-compiler (SQLite is
# compiled in). Result: target/aarch64-unknown-linux-gnu/release/noeud
#
# Usage: ./noeud/pi/construire_pour_pi.sh            (64-bit Pi: Pi 3/4/5, Zero 2)
#        CIBLE=armv7-unknown-linux-gnueabihf ./noeud/pi/construire_pour_pi.sh   (32-bit OS)
set -euo pipefail
cd "$(dirname "$0")/../.."
CIBLE="${CIBLE:-aarch64-unknown-linux-gnu}"

rustup target add "$CIBLE"
command -v cargo-zigbuild >/dev/null || cargo install --locked cargo-zigbuild

# Zig from PyPI in a private virtual environment (no system-wide install).
ZIG_VENV="${XDG_DATA_HOME:-$HOME/.local/share}/tilo/zig-venv"
if [ ! -x "$ZIG_VENV/bin/python3" ]; then
    python3 -m venv "$ZIG_VENV"
    "$ZIG_VENV/bin/pip" install --quiet ziglang
fi
export PATH="$ZIG_VENV/bin:$PATH"

cargo zigbuild --release -p noeud --target "$CIBLE.2.31"
echo
echo "Built: target/$CIBLE/release/noeud"
echo "Copy it to the Pi, for example:"
echo "  scp target/$CIBLE/release/noeud noeud/pi/tilo-noeud.service noeud/pi/installer_sur_pi.sh pi@raspberrypi.local:"
