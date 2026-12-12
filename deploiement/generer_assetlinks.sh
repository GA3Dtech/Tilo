#!/usr/bin/env bash
# Writes deploiement/ga3dtech.github.io/.well-known/assetlinks.json from the release key's
# certificate fingerprint (public information), so Android opens https://ga3dtech.github.io/Tilo/p…
# links directly in the Tilo app. Run after app/android/creer_cle_publication.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
PROPRIETES="$HOME/.config/tilo/key.properties"
[ -f "$PROPRIETES" ] || { echo "No release key yet: run app/android/creer_cle_publication.sh first."; exit 1; }
lire() { grep "^$1=" "$PROPRIETES" | cut -d= -f2-; }
EMPREINTE=$(keytool -list -v -keystore "$(lire storeFile)" -alias "$(lire keyAlias)" -storepass "$(lire storePassword)" \
  | grep -m1 "SHA256:" | sed 's/.*SHA256: *//')
PAQUET=$(grep -m1 'applicationId' app/android/app/build.gradle.kts | sed 's/.*"\(.*\)".*/\1/')
cat > deploiement/ga3dtech.github.io/.well-known/assetlinks.json <<JSON
[{
  "relation": ["delegate_permission/common.handle_all_urls"],
  "target": {
    "namespace": "android_app",
    "package_name": "$PAQUET",
    "sha256_cert_fingerprints": ["$EMPREINTE"]
  }
}]
JSON
echo "Written for $PAQUET ($EMPREINTE)."
