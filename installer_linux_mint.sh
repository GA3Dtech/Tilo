#!/usr/bin/env bash
# Tilleul : installe tout ce qu'il faut sur Linux Mint (21 ou 22, base Ubuntu).
#
#   Rust (cargo), la démo web (WebAssembly), Flutter, le SDK Android sans Android Studio,
#   et un émulateur Android prêt à l'emploi.
#
# À lancer depuis la racine du dépôt :   bash installer_linux_mint.sh
# Options :  --sans-android   seulement Rust et la démo web (pas de Flutter ni d'Android)
#            --sans-tests     ne lance pas les tests à la fin
#
# Le script peut être relancé sans risque : il saute ce qui est déjà installé.
# Il demande ton mot de passe une fois (sudo) pour les paquets système.

set -euo pipefail

AVEC_ANDROID=1
AVEC_TESTS=1
for option in "$@"; do
  case "$option" in
    --sans-android) AVEC_ANDROID=0 ;;
    --sans-tests) AVEC_TESTS=0 ;;
    *) echo "Option inconnue : $option" >&2; exit 1 ;;
  esac
done

DEPOT="$(cd "$(dirname "$0")" && pwd)"
WASM_BINDGEN_VERSION="0.2.130"   # doit être celle de demo-web/Cargo.toml
FRB_VERSION="2.13.0"             # doit être celle de app/rust/Cargo.toml
FLUTTER_DIR="$HOME/flutter"
ANDROID_HOME_DIR="$HOME/Android/Sdk"
ANDROID_API="35"
CMDLINE_TOOLS_ZIPS=(commandlinetools-linux-14742923_latest.zip commandlinetools-linux-11076708_latest.zip)
PROFIL="$HOME/.bashrc"

etape() { printf '\n\033[1;32m==> %s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }

# Ajoute une ligne au ~/.bashrc si elle n'y est pas déjà.
ajouter_profil() {
  grep -qxF "$1" "$PROFIL" 2>/dev/null || echo "$1" >> "$PROFIL"
}

if [ ! -f "$DEPOT/Cargo.toml" ] || [ ! -d "$DEPOT/noyau" ]; then
  echo "Lance ce script depuis la racine du dépôt Tilleul (là où se trouve Cargo.toml)." >&2
  exit 1
fi

# --------------------------------------------------------------------------
etape "1/6 Paquets système (git, compilateur C, Java 17, outils)"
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
etape "3/6 Démo web (WebAssembly)"
rustup target add wasm32-unknown-unknown
if ! wasm-bindgen --version 2>/dev/null | grep -q "$WASM_BINDGEN_VERSION"; then
  cargo install wasm-bindgen-cli --version "$WASM_BINDGEN_VERSION" --locked
fi
(cd "$DEPOT" && bash demo-web/construire.sh)
note "Démo construite. Pour l'ouvrir : python3 -m http.server -d demo-web/dist  puis http://localhost:8000"

if [ "$AVEC_ANDROID" = 1 ]; then
  # ------------------------------------------------------------------------
  etape "4/6 SDK Android (sans Android Studio) et émulateur"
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
      echo "Téléchargement des outils Android impossible. Prends le zip « Command line tools only »" >&2
      echo "sur https://developer.android.com/studio#command-tools et relance le script." >&2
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
  # Le NDK : Gradle télécharge lui-même la version que Flutter demande (licences acceptées).
  yes | sdkmanager --licenses >/dev/null || true

  if ! avdmanager list avd 2>/dev/null | grep -q "Name: tilleul"; then
    echo "no" | avdmanager create avd -n tilleul -k "system-images;android-$ANDROID_API;google_apis;x86_64" -d pixel_6
  fi

  # Accélération de l'émulateur (KVM).
  if ! groups "$USER" | grep -qw kvm; then
    sudo usermod -aG kvm "$USER"
    note "Tu as été ajouté au groupe kvm : déconnecte-toi puis reconnecte-toi pour que l'émulateur soit rapide."
  fi

  ajouter_profil "export ANDROID_HOME=\"$ANDROID_HOME_DIR\""
  ajouter_profil "export ANDROID_SDK_ROOT=\"$ANDROID_HOME_DIR\""
  ajouter_profil 'export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"'

  # ------------------------------------------------------------------------
  etape "5/6 Flutter et le pont Rust"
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

  # Dossiers android/, ios/, rust_builder/ : générés, ils ne sont pas dans le dépôt.
  if [ ! -d "$DEPOT/app/android" ]; then
    (cd "$DEPOT/app" && bash installer_flutter.sh)
  else
    (cd "$DEPOT/app" && flutter_rust_bridge_codegen generate && flutter pub get)
  fi

  # Autorisations Android (internet, caméra pour les QR codes, localisation approximative).
  MANIFESTE="$DEPOT/app/android/app/src/main/AndroidManifest.xml"
  if [ -f "$MANIFESTE" ]; then
    for permission in INTERNET CAMERA ACCESS_COARSE_LOCATION; do
      if ! grep -q "android.permission.$permission\"" "$MANIFESTE"; then
        sed -i "0,/<application/s##    <uses-permission android:name=\"android.permission.$permission\"/>\n    <application#" "$MANIFESTE"
      fi
    done
    note "Autorisations ajoutées dans AndroidManifest.xml."
  fi

  flutter doctor || true
fi

# --------------------------------------------------------------------------
if [ "$AVEC_TESTS" = 1 ]; then
  etape "6/6 Tests (cœur, simulation, réseau)"
  (cd "$DEPOT" && cargo test --workspace --exclude demo-web --exclude pont)
else
  etape "6/6 Tests sautés (--sans-tests)"
fi

cat <<FIN

Terminé. Ouvre un nouveau terminal (ou : source ~/.bashrc), puis :

  Démo web       python3 -m http.server -d demo-web/dist      → http://localhost:8000
  Tests          cargo test --workspace --exclude demo-web --exclude pont
FIN
if [ "$AVEC_ANDROID" = 1 ]; then
  cat <<FIN
  Émulateur      emulator -avd tilleul &
  Appli          cd app && flutter run          (la première compilation est longue)
FIN
fi
