# Publishing: web demo, point viewer and App Links (GitHub Pages)

Everything public lives on GitHub Pages, under the `GA3Dtech` account:

| Address | What | Source |
|---|---|---|
| `https://ga3dtech.github.io/Tilo/` | the web demo | `demo-web/dist` in this repository |
| `https://ga3dtech.github.io/Tilo/p/#pt1.…` | the Tilo point viewer, target of every printed QR code | `voir-web/dist` |
| `https://ga3dtech.github.io/.well-known/assetlinks.json` | tells Android that these links belong to the Tilo app | repository `GA3Dtech/GA3Dtech.github.io` (files in `deploiement/ga3dtech.github.io/`) |

The viewer reads the point from the URL fragment (`#pt1.…`), which browsers never send to the
server: GitHub only serves static files and learns nothing about which point was scanned.

## One-time setup

1. **Release signing key** (once, on the build PC):
   ```bash
   ./app/android/creer_cle_publication.sh
   ```
   It creates `~/.config/tilo/tilo-publication.jks` and `~/.config/tilo/key.properties`, outside
   the repository. **Back both up** (USB key, password manager): without them, no update can be
   installed over the published app. Release builds use this key automatically from now on.
2. **assetlinks.json** from that key:
   ```bash
   ./deploiement/generer_assetlinks.sh
   ```
3. **Pages for this repository**: on GitHub, `Tilo` → Settings → Pages → Source: **GitHub
   Actions**. The workflow `.github/workflows/pages.yml` publishes the demo and the viewer at each
   push to `main` that changes them (the repository must be public on a free plan).
4. **Root site**: create the repository **`GA3Dtech.github.io`** (exactly this name, public),
   copy the content of `deploiement/ga3dtech.github.io/` into it (including the hidden
   `.nojekyll` and `.well-known/`), push, then Settings → Pages → Source: *Deploy from a branch*,
   `main`, `/ (root)`.
5. **Check**: `https://ga3dtech.github.io/.well-known/assetlinks.json` shows the fingerprint, and
   Google's tester answers "linked":
   `https://digitalassetlinks.googleapis.com/v1/statements:list?source.web.site=https://ga3dtech.github.io&relation=delegate_permission/common.handle_all_urls`

## Changing the signing key on phones that already have Tilo

Android refuses to install an app signed with another key over the old one. Phones that have a
build signed with the debug key must **uninstall Tilo first**, which erases its data:

1. In the old app: **Me → Backup**, save the encrypted backup and keep the passphrase.
2. Uninstall Tilo, install the new APK, choose **"I lost my phone: restore a backup"**.

Contacts come back as "met (to confirm)" until the next meeting anyway (0.7, proof of meeting).

## Test APK for testers (GitHub Releases)

```bash
./deploiement/publier_apk.sh "What changed, in one or two sentences"
```

It builds the APK signed with the release key, checks the signature against `assetlinks.json`,
tags `vX.Y.Z` (bumping the version in `app/pubspec.yaml` if it was already released), pushes and
creates the GitHub release with `tilo.apk` (arm64) and `tilo-armv7.apk` (older phones). Stable
links, used by the point viewer, the demo and the app's updater:

- `https://github.com/GA3Dtech/Tilo/releases/latest/download/tilo.apk`
- `https://github.com/GA3Dtech/Tilo/releases/latest/download/tilo-armv7.apk`

The app checks `api.github.com/repos/GA3Dtech/Tilo/releases/latest` at most once a day (Me → App
update, can be turned off) and opens the APK link in the browser; Android installs it over the
current app, data kept, because the signing key is the same.

## Every release

```bash
./demo-web/construire.sh && ./voir-web/construire.sh   # when the core, the demo or the viewer changed
cd app && flutter build apk --release --split-per-abi    # signed with the release key
```

Commit the `dist/` folders; the push to `main` publishes them. The viewer's build prints the
SHA-256 of `voir_web_bg.wasm`: put it in the release notes so anyone can check the published
viewer is the one built from this code.
