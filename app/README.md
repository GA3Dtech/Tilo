# Tilo app

Flutter UI for Tilo, a local, trust-based peer-to-peer social network. The UI is a thin layer over the Rust core (`noyau`, `noeud`), reached through [flutter_rust_bridge](https://github.com/fzyzcjy/flutter_rust_bridge) 2.13.0.

- Dart package: `pont` (Flutter side), screens in `lib/ecrans/`
- Bridge crate: `rust/` (crate `pont`), API in `rust/src/api/`
- Generated code (do not edit): `lib/src/rust/` and `rust/src/frb_generated.rs`

The flutter_rust_bridge versions of the Rust crate, the codegen tool and the Dart package must be identical (2.13.0).

## Setup

From the repository root, see `../installer_linux_mint.sh` (system dependencies, Rust, Flutter) and `installer_flutter.sh` in this folder (Flutter and flutter_rust_bridge integration).

## Regenerate the bridge

After changing anything in `rust/src/api/`:

```sh
flutter_rust_bridge_codegen generate
```

## Run

```sh
flutter run
```

Check the Rust side with `cargo check -p pont` from the repository root.

## Permissions

Android (`AndroidManifest.xml`):

- `INTERNET`
- `CAMERA` (scanning invitation QR codes)
- `ACCESS_COARSE_LOCATION` (approximate location, reduced to a 5 km area)

iOS (`Info.plist`):

- `NSCameraUsageDescription`
- `NSLocationWhenInUseUsageDescription`
- `NSPhotoLibraryUsageDescription`

## Status

Some bridge functions have no screen yet: direct messages, backup, score, the "around me" neighbourhood, and linked computers.
