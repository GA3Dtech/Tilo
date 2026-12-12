#!/usr/bin/env bash
# Publishes the test APK as a GitHub release, so testers download it from a stable link and the
# app finds its updates (app/lib/mise_a_jour.dart):
#   https://github.com/GA3Dtech/Tilo/releases/latest/download/tilo.apk         (arm64, most phones)
#   https://github.com/GA3Dtech/Tilo/releases/latest/download/tilo-armv7.apk   (older 32-bit phones)
#
#   ./deploiement/publier_apk.sh "What changed, in one or two sentences"
#
# The version comes from app/pubspec.yaml (`version: X.Y.Z+N`). If vX.Y.Z is already released,
# it is bumped first (Z+1, N+1) and committed. Needs: gh (logged in), the release key
# (~/.config/tilo/key.properties, see docs/PUBLICATION.md), a clean tree on main.
set -euo pipefail
cd "$(dirname "$0")/.."
NOTES="${1:-Test version.}"

[ "$(git branch --show-current)" = "main" ] || { echo "Switch to main first."; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Commit or stash your changes first."; exit 1; }
[ -f "$HOME/.config/tilo/key.properties" ] || { echo "No release key: app/android/creer_cle_publication.sh"; exit 1; }

version_actuelle() { grep -m1 '^version:' app/pubspec.yaml | sed 's/version: *//'; }
V=$(version_actuelle)
NOM=${V%+*}; CODE=${V#*+}
if git rev-parse -q --verify "refs/tags/v$NOM" >/dev/null || gh release view "v$NOM" >/dev/null 2>&1; then
  IFS=. read -r MAJ MIN PAT <<<"$NOM"
  NOM="$MAJ.$MIN.$((PAT + 1))"; CODE=$((CODE + 1))
  sed -i "s/^version: .*/version: $NOM+$CODE/" app/pubspec.yaml
  git commit -qm "Release $NOM" app/pubspec.yaml
  echo "Version bumped to $NOM ($CODE)."
fi

echo "Building Tilo $NOM…"
(cd app && flutter build apk --release --split-per-abi)
SORTIE=app/build/app/outputs/flutter-apk

# The APK must be signed with the key whose fingerprint is published in assetlinks.json.
APKSIGNER=$(ls -d "$HOME"/Android/Sdk/build-tools/*/apksigner 2>/dev/null | tail -1)
if [ -n "$APKSIGNER" ]; then
  SIGNE=$("$APKSIGNER" verify --print-certs "$SORTIE/app-arm64-v8a-release.apk" | grep -m1 'SHA-256' | awk '{print toupper($NF)}')
  ATTENDU=$(grep -o '"[0-9A-F:]\{95\}"' deploiement/ga3dtech.github.io/.well-known/assetlinks.json | tr -d '":')
  [ "$SIGNE" = "$ATTENDU" ] || { echo "The APK is not signed with the published key ($SIGNE)."; exit 1; }
fi

DOSSIER=$(mktemp -d)
cp "$SORTIE/app-arm64-v8a-release.apk" "$DOSSIER/tilo.apk"
cp "$SORTIE/app-armeabi-v7a-release.apk" "$DOSSIER/tilo-armv7.apk"

git tag -a "v$NOM" -m "Tilo $NOM"
git push origin main "v$NOM"
gh release create "v$NOM" "$DOSSIER/tilo.apk" "$DOSSIER/tilo-armv7.apk" \
  --title "Tilo $NOM (test)" --latest \
  --notes "$NOTES

Install: download **tilo.apk** on your Android phone, open it and allow the installation (older 32-bit phones: tilo-armv7.apk). Already installed? The app offers the update itself (Me → App update)."
rm -rf "$DOSSIER"
echo "Published: https://github.com/GA3Dtech/Tilo/releases/tag/v$NOM"
