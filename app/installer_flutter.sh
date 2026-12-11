#!/usr/bin/env bash
# Sets up the Flutter app on your machine (Flutter and Rust installed).
# Run once from the app/ folder: ./installer_flutter.sh
set -euo pipefail
cd "$(dirname "$0")"

FRB_VERSION="2.13.0"

# 1. Code generation tool, at the same version as the Rust crate.
if ! flutter_rust_bridge_codegen --version 2>/dev/null | grep -q "$FRB_VERSION"; then
  cargo install flutter_rust_bridge_codegen --version "$FRB_VERSION" --locked
fi

# 2. Platform folders (android/, ios/). Existing files are left untouched.
flutter create --platforms=android,ios --project-name reseau_local --org ch.reseaulocal .

# 3. Rust wiring: adds rust_builder/ (cargokit) and the pubspec dependencies.
#    Our existing files (lib/, rust/) are kept.
flutter_rust_bridge_codegen integrate --rust-crate-dir rust --rust-crate-name pont \
  --no-write-lib --no-integration-test
rm -f rust/src/api/simple.rs   # template example, not needed here
rm -f test/widget_test.dart    # Flutter template test, does not match the app

# 4. Dart <-> Rust code generation, then dependencies.
flutter_rust_bridge_codegen generate
flutter pub get

echo
echo "Ready. Add the permissions (see README, Permissions section), then: flutter run"
