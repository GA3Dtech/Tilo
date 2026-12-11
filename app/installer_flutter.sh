#!/usr/bin/env bash
# Prépare l'appli Flutter sur ta machine (Flutter et Rust installés).
# À lancer une seule fois depuis le dossier app/ : ./installer_flutter.sh
set -euo pipefail
cd "$(dirname "$0")"

FRB_VERSION="2.13.0"

# 1. Outil de génération, à la même version que le crate Rust.
if ! flutter_rust_bridge_codegen --version 2>/dev/null | grep -q "$FRB_VERSION"; then
  cargo install flutter_rust_bridge_codegen --version "$FRB_VERSION" --locked
fi

# 2. Dossiers des plateformes (android/, ios/). Les fichiers existants ne sont pas touchés.
flutter create --platforms=android,ios --project-name reseau_local --org ch.reseaulocal .

# 3. Branchement de Rust : ajoute rust_builder/ (cargokit) et les dépendances du pubspec.
#    Nos fichiers existants (lib/, rust/) sont conservés.
flutter_rust_bridge_codegen integrate --rust-crate-dir rust --rust-crate-name pont \
  --no-write-lib --no-integration-test
rm -f rust/src/api/simple.rs   # exemple du modèle, inutile ici
rm -f test/widget_test.dart    # test du modèle Flutter, ne correspond pas à l'appli

# 4. Génération du code Dart <-> Rust, puis dépendances.
flutter_rust_bridge_codegen generate
flutter pub get

echo
echo "Prêt. Ajoute les autorisations (voir README, section Autorisations), puis : flutter run"
