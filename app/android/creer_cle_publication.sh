#!/usr/bin/env bash
# Creates Tilo's release signing key, once, OUTSIDE the repository:
#   ~/.config/tilo/tilo-publication.jks  and  ~/.config/tilo/key.properties
# keytool asks for the password itself; it is then written to key.properties (readable by you only)
# so that `flutter build apk --release` can sign. Back up both files somewhere safe (a USB key, a
# password manager): without them, no update can be installed over the published app.
set -euo pipefail
DOSSIER="$HOME/.config/tilo"
CLE="$DOSSIER/tilo-publication.jks"
PROPRIETES="$DOSSIER/key.properties"
ALIAS="tilo"
if [ -e "$CLE" ]; then
  echo "A key already exists: $CLE (nothing done)."
  exit 0
fi
mkdir -p "$DOSSIER" && chmod 700 "$DOSSIER"
read -r -s -p "Password for the new key (12 characters or more): " MDP; echo
read -r -s -p "Again: " MDP2; echo
[ "$MDP" = "$MDP2" ] || { echo "The two passwords differ."; exit 1; }
[ "${#MDP}" -ge 12 ] || { echo "Too short."; exit 1; }
keytool -genkeypair -v -keystore "$CLE" -alias "$ALIAS" -keyalg RSA -keysize 4096 -validity 10000 \
  -storepass "$MDP" -keypass "$MDP" -dname "CN=Tilo, O=GA3D, C=CH"
umask 077
cat > "$PROPRIETES" <<PROPS
storeFile=$CLE
storePassword=$MDP
keyAlias=$ALIAS
keyPassword=$MDP
PROPS
chmod 600 "$PROPRIETES" "$CLE"
echo "Key created. Now: ./deploiement/generer_assetlinks.sh, then rebuild the APK."
