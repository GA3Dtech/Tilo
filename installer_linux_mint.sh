#!/usr/bin/env bash
# Tilo: installs everything needed on Linux Mint (21 or 22, Ubuntu-based).
#
#   Rust (cargo), the web demo (WebAssembly), Flutter, the Android SDK without Android Studio,
#   and a ready-to-use Android emulator.
#
# Run from the repository root:   bash installer_linux_mint.sh
# Options:  --sans-android   only Rust and the web demo (no Flutter or Android)
#           --sans-tests     do not run the tests at the end
#
# The script is safe to re-run: it skips whatever is already installed.
# It asks for your password once (sudo) for the system packages.

set -euo pipefail

AVEC_ANDROID=1
AVEC_TESTS=1
for option in "$@"; do
  case "$option" in
    --sans-android) AVEC_ANDROID=0 ;;
    --sans-tests) AVEC_TESTS=0 ;;
    *) echo "Unknown option: $option" >&2; exit 1 ;;
  esac
done

DEPOT="$(cd "$(dirname "$0")" && pwd)"
WASM_BINDGEN_VERSION="0.2.130"   # must match demo-web/Cargo.toml
FRB_VERSION="2.13.0"             # must match app/rust/Cargo.toml
FLUTTER_DIR="$HOME/flutter"
ANDROID_HOME_DIR="$HOME/Android/Sdk"
ANDROID_API="35"
CMDLINE_TOOLS_ZIPS=(commandlinetools-linux-14742923_latest.zip commandlinetools-linux-11076708_latest.zip)
PROFIL="$HOME/.bashrc"

etape() { printf '\n\033[1;32m==> %s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }

# Appends a line to ~/.bashrc if it is not already there.
ajouter_profil() {
  grep -qxF "$1" "$PROFIL" 2>/dev/null || echo "$1" >> "$PROFIL"
}

if [ ! -f "$DEPOT/Cargo.toml" ] || [ ! -d "$DEPOT/noyau" ]; then
  echo "Run this script from the root of the Tilo repository (where Cargo.toml is)." >&2
  exit 1
fi

# --------------------------------------------------------------------------
etape "1/6 System packages (git, C compiler, Java 17, tools)"
PAQUETS=(git curl wget unzip zip xz-utils build-essential pkg-config clang cmake ninja-build python3 ca-certificates)
if [ "$AVEC_ANDROID" = 1 ]; then
  PAQUETS+=(openjdk-17-jdk libglu1-mesa qemu-kvm cpu-checker)
fi
sudo apt-get update
sudo apt-get install -y "${PAQUETS[@]}"

# --------------------------------------------------------------------------
etape "2/6 Rust (rustup, cargo)"
if ! command -v rustup >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile default
fi
# shellcheck disable=SC1091
source "$HOME/.cargo/env"
rustup update stable
rustup default stable
note "$(rustc --version)"

# --------------------------------------------------------------------------
etape "3/6 Web demo (WebAssembly)"
rustup target add wasm32-unknown-unknown
if ! wasm-bindgen --version 2>/dev/null | grep -q "$WASM_BINDGEN_VERSION"; then
  cargo install wasm-bindgen-cli --version "$WASM_BINDGEN_VERSION" --locked
fi
(cd "$DEPOT" && bash demo-web/construire.sh)
note "Demo built. To open it: python3 -m http.server -d demo-web/dist  then http://localhost:8000"

if [ "$AVEC_ANDROID" = 1 ]; then
  # ------------------------------------------------------------------------
  etape "4/6 Android SDK (without Android Studio) and emulator"
  export ANDROID_HOME="$ANDROID_HOME_DIR"
  export ANDROID_SDK_ROOT="$ANDROID_HOME_DIR"
  SDKMANAGER="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
  if [ ! -x "$SDKMANAGER" ]; then
    mkdir -p "$ANDROID_HOME/cmdline-tools"
    tmp="$(mktemp -d)"
    telecharge=0
    for zip in "${CMDLINE_TOOLS_ZIPS[@]}"; do
      if wget -q --show-progress -O "$tmp/outils.zip" "https://dl.google.com/android/repository/$zip"; then
        telecharge=1
        break
      fi
    done
    if [ "$telecharge" = 0 ]; then
      echo "Could not download the Android tools. Get the \"Command line tools only\" zip" >&2
      echo "from https://developer.android.com/studio#command-tools and re-run the script." >&2
      exit 1
    fi
    unzip -q "$tmp/outils.zip" -d "$tmp"
    rm -rf "$ANDROID_HOME/cmdline-tools/latest"
    mv "$tmp/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
    rm -rf "$tmp"
  fi
  export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"
  yes | sdkmanager --licenses >/dev/null || true
  sdkmanager --install \
    "cmdline-tools;latest" \
    "platform-tools" \
    "emulator" \
    "platforms;android-$ANDROID_API" \
    "build-tools;$ANDROID_API.0.0" \
    "system-images;android-$ANDROID_API;google_apis;x86_64"
  # The NDK: Gradle downloads the version Flutter asks for by itself (licences accepted).
  yes | sdkmanager --licenses >/dev/null || true

  if ! avdmanager list avd 2>/dev/null | grep -q "Name: tilo"; then
    echo "no" | avdmanager create avd -n tilo -k "system-images;android-$ANDROID_API;google_apis;x86_64" -d pixel_6
  fi

  # Emulator acceleration (KVM).
  if ! groups "$USER" | grep -qw kvm; then
    sudo usermod -aG kvm "$USER"
    note "You were added to the kvm group: log out and back in for the emulator to be fast."
  fi

  ajouter_profil "export ANDROID_HOME=\"$ANDROID_HOME_DIR\""
  ajouter_profil "export ANDROID_SDK_ROOT=\"$ANDROID_HOME_DIR\""
  ajouter_profil 'export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"'

  # ------------------------------------------------------------------------
  etape "5/6 Flutter and the Rust bridge"
  if [ ! -d "$FLUTTER_DIR" ]; then
    git clone --depth 1 -b stable https://github.com/flutter/flutter.git "$FLUTTER_DIR"
  fi
  export PATH="$FLUTTER_DIR/bin:$PATH"
  ajouter_profil "export PATH=\"$FLUTTER_DIR/bin:\$PATH\""
  flutter config --no-analytics >/dev/null
  flutter config --android-sdk "$ANDROID_HOME_DIR" >/dev/null
  yes | flutter doctor --android-licenses >/dev/null || true
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android

  if ! flutter_rust_bridge_codegen --version 2>/dev/null | grep -q "$FRB_VERSION"; then
    cargo install flutter_rust_bridge_codegen --version "$FRB_VERSION" --locked
  fi

  # android/, ios/, rust_builder/ folders: generated, they are not in the repository.
  if [ ! -d "$DEPOT/app/android" ]; then
    (cd "$DEPOT/app" && bash installer_flutter.sh)
  else
    (cd "$DEPOT/app" && flutter_rust_bridge_codegen generate && flutter pub get)
  fi

  # Android permissions (internet, camera for QR codes, approximate location).
  MANIFESTE="$DEPOT/app/android/app/src/main/AndroidManifest.xml"
  if [ -f "$MANIFESTE" ]; then
    for permission in INTERNET CAMERA ACCESS_COARSE_LOCATION; do
      if ! grep -q "android.permission.$permission\"" "$MANIFESTE"; then
        sed -i "0,/<application/s##    <uses-permission android:name=\"android.permission.$permission\"/>\n    <application#" "$MANIFESTE"
      fi
    done
    note "Permissions added to AndroidManifest.xml."
  fi

  flutter doctor || true
fi

# --------------------------------------------------------------------------
if [ "$AVEC_TESTS" = 1 ]; then
  etape "6/6 Tests (core, simulation, network)"
  (cd "$DEPOT" && cargo test --workspace --exclude demo-web --exclude pont)
else
  etape "6/6 Tests skipped (--sans-tests)"
fi

cat <<FIN

Done. Open a new terminal (or: source ~/.bashrc), then:

  Web demo       python3 -m http.server -d demo-web/dist      → http://localhost:8000
  Tests          cargo test --workspace --exclude demo-web --exclude pont
FIN
if [ "$AVEC_ANDROID" = 1 ]; then
  cat <<FIN
  Emulator       emulator -avd tilo &
  App            cd app && flutter run          (the first build is slow)
FIN
fi
