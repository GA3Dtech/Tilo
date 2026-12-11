# Tilleul — réseau social local et de confiance · prototype 0.4

De vraies personnes, sous leur vrai nom, qui s'ajoutent en face à face et échangent
de pair à pair des posts courts et légers. Pas de serveur central, et les données
restent sur les appareils.

Licence prévue : AGPL-3.0-or-later. Le fichier `LICENSE` reste à ajouter (texte
officiel : https://www.gnu.org/licenses/agpl-3.0.txt).

## Nouveautés de la 0.4

- **Relais par les proches** : un post pour un groupe peut être relayable si l'auteur le veut ;
  le relais part alors vers tous les contacts de qui relaie (désactivé par défaut).
- **Autour de moi** : un post publié seulement « à la ronde » circule aussi dans le canal du
  quartier, comme un hashtag ; on s'y inscrit avec un rayon, et le fil a un filtre 📍.
- **Rue centrale** : les vitrines des contacts et des voisins du quartier ; la page de chaque
  personne montre sa boutique (vitrine) et ses posts actuels.
- **Messages directs** signés, transportés par la synchronisation habituelle (testé sur Iroh),
  jamais par un relais communautaire.
- **Réseau** : carte à 5 km près, graphe des liens et des parrainages, position exacte
  partagée seulement avec la famille choisie (niveau), révocable.
- **Explorateur de sujets** : sujets du moment, aperçu sans rien garder, suivre.
- **Score d'expérience** : activité plafonnée à 10 points par jour, sanctions des parrains,
  blocage de 7 jours sous −30 ; il agrandit la vitrine (3 à 24 places).
- **Sauvegarde chiffrée** (Argon2id + ChaCha20-Poly1305) : identité, contacts, vitrine,
  messages, réglages ; restauration sur un nouvel appareil avec la même clé.
- **Modération plus robuste** : pas de vote pour un parrain que l'auteur parraine en retour
  (jury extérieur sinon) ; les parrains perdent des points quand leur filleul est sanctionné.

- **L'appli sur ordinateur** (« appareil lié ») : le navigateur affiche un code (QR) avec une
  clé de session jetable ; le téléphone le scanne (empreinte de six chiffres à comparer),
  choisit accès complet ou lecture seule, 30 jours au plus. Chaque action de l'ordinateur
  est un ordre signé et numéroté (`noyau::pilotage`), vérifié et exécuté par le téléphone,
  qui ne renvoie que l'affichage. Rien n'est stocké côté ordinateur ; révocation depuis le
  téléphone. Transport Iroh `tilleul/pilotage/0` (+ `tilleul/liaison/0` pour confirmer),
  testé de bout en bout (`noeud/tests/pilotage.rs`). Dans la démo : fenêtre « Sur
  l'ordinateur » sous les téléphones, et Profil › Ordinateurs liés.

Limites propres à la 0.4 :

- Client web réel : Iroh compile pour `wasm32-unknown-unknown` (vérifié, fonctionnalité
  `tls-ring`), mais la page web qui l'embarque reste à assembler ; le client `Ordinateur`
  du crate `noeud` tourne en natif. Le pont Flutter expose `lier_ordinateur`,
  `appareils_lies`, `delier_ordinateur`, sans écran Flutter encore.

- Quartier, sujets, explorateur et modération : dans le cœur et la démo, pas encore sur le
  vrai réseau (salons iroh-gossip à faire). Le score est calculé sur l'appareil de la
  personne : les sanctions devront devenir des décisions signées vérifiées par les autres.
- Messages stockés en clair sur les deux appareils (le transport Iroh est chiffré).
- Pont Flutter : fonctions ajoutées (messages, sauvegarde, score, quartier), mais pas encore
  d'écrans Flutter pour elles.

## Nouveautés de la 0.3

- **Manifeste signé par destinataire** : à chaque échange, l'auteur envoie à chaque
  contact la liste exacte des posts qu'il peut voir ; le reste est effacé chez lui.
  Restreindre, modifier, suspendre, sortir de la vitrine et mettre son profil en
  pause agissent donc aussi sur les copies déjà reçues, relais compris (les deux
  bugs vus dans la 0.2 sont corrigés par là).
- **Interrupteur général** : tout le profil en pause d'un geste, puis réactivé.
- **Modifier / suspendre / supprimer** un post ; les relais suivent la nouvelle version.
- **Groupes** Famille, Pro, Voisins, Connaissances, 3 niveaux chacun (le 2 inclut le 1),
  plus un rayon en km. Un post réservé à des groupes n'est pas relayable ; un post
  « à la ronde » reste dans son rayon même relayé.
- **Sujets publics** (#rust…) pour aller au-delà de ses connaissances, volontairement
  des deux côtés ; proposition de contact « connu·e en ligne ».
- **Signalement jugé par les parrains** (maintenir, retirer, proposer une modification) ;
  re-signaler un post déjà jugé le freine dans le cercle du signaleur.
- **Démo** : 8 personnes, visite guidée en 13 étapes.

Limites propres à la 0.3 :

- Les sujets publics et la modération existent dans le cœur et la démo, mais ne
  passent **pas encore par le vrai réseau Iroh** (à faire : salons par sujet avec
  iroh-gossip, transmission des signalements et des votes).
- **Base de données v3** : à la première ouverture, les posts et contacts des versions
  précédentes sont effacés (le compte est gardé).
- Les écrans Flutter ont été adaptés (audience à la publication, modifier/suspendre,
  groupes des contacts, interrupteur de pause) mais **pas compilés ici** : relancer
  `flutter_rust_bridge_codegen generate` puis `flutter run`.

## Nouveautés de la 0.2

- **Démo web** (`demo-web/`) : 4 téléphones virtuels, un nœud perso et un relais
  communautaire dans le navigateur, avec une visite guidée. Elle tourne
  avec le **vrai cœur Rust** compilé en WebAssembly : seuls le réseau et le temps sont
  simulés. C'est aussi l'endroit le plus rapide pour essayer une idée avant de la coder sur mobile.
- **Cœur refactoré** : stockage interchangeable (SQLite sur mobile, mémoire dans le
  navigateur), horloge simulable, protocole de synchronisation indépendant du transport.
- **Relais signés** : un post relayé contient le post d'origine avec sa signature ;
  au plus 3 relais successifs ; impossible de relayer un post « non relayable ».
- **Vitrine et expiration** : les posts disparaissent partout après 7 jours, sauf
  les 12 au plus que l'auteur garde dans sa vitrine (liste signée).
- **Chaîne de confiance** : les parrainages signés voyagent dans les invitations ;
  chaque post affiche « Contact direct · parrainé·e par … » ou « Connu·e via … ».
- **Protection** : masquer (on ne télécharge plus ses posts) et restreindre (on ne
  lui envoie plus rien, il vous croit inactif).
- **Nœud perso** : un second appareil avec la même identité sert vos posts quand
  votre téléphone dort.
- **Persistance temporaire** : un relais peut héberger les posts d'un nouveau membre
  pendant 7 jours, puis tout expire.
- **Appli Flutter et outil `noeud`** : relais, vitrine, masquage et chaîne de
  confiance disponibles.

## Structure

```
noyau/        Cœur Rust sans réseau : identité, posts, relais, vitrine, médias, synchro
              (feature « sqlite » par défaut ; sans elle, compile pour WebAssembly)
noeud/        Réseau réel avec Iroh + outil en ligne de commande (nœud perso, Raspberry Pi)
simulation/   Monde simulé : appareils, veille, réseau et temps virtuels (tests natifs)
demo-web/     Démo web en Leptos (WebAssembly) + page index.html
app/          Appli Flutter ; app/rust = crate « pont » (flutter_rust_bridge)
```

## Essayer

```bash
cargo test -p noyau -p simulation -p noeud   # 27 tests, dont un test réseau Iroh
./essai_local.sh photo.jpg animation.gif     # Alice et Bob en vrai pair à pair, sur une machine
```

### Démo web

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # même version que le crate wasm-bindgen
./demo-web/construire.sh
python3 -m http.server -d demo-web/dist      # puis http://localhost:8000
```

Le dossier `demo-web/dist/` (3 fichiers, environ 1,7 Mo dont 1,6 Mo de WebAssembly,
580 Ko compressé) se publie tel quel sur n'importe quel hébergement statique.

### Outil `noeud`

```bash
noeud --dossier alice creer --nom "Alice Martin" --lat 46.52 --lon 6.63
noeud --dossier alice invitation                # à transmettre à un proche
noeud --dossier alice ajouter inv1…
noeud --dossier alice publier "Texte" --fichier photo.jpg [--non-relayable] \
      [--groupe famille:1]… [--rayon 5] [--sujet rust]   # sans choix : tous les contacts
noeud --dossier alice classer "Bob Favre" famille 1
noeud --dossier alice modifier ab12cd34 "Nouveau texte"
noeud --dossier alice suspendre ab12cd34 [--reactiver]
noeud --dossier alice pause [--reactiver]
noeud --dossier alice fil                       # chaque post affiche un identifiant court [ab12cd34]
noeud --dossier alice relayer ab12cd34 --commentaire "Ça peut intéresser"
noeud --dossier alice vitrine ab12cd34
noeud --dossier alice servir                    # en continu : sert et synchronise toutes les 30 s
```

Sans `--local`, le nœud passe par les relais publics de n0 (l'équipe d'Iroh). Avec
`--local`, il reste sur le réseau local.

## Appli Flutter

Si tu avais déjà installé la 0.1 : copie les nouveaux fichiers par-dessus ton dossier
(les dossiers `android/`, `ios/` et `rust_builder/` générés chez toi restent valables),
puis dans `app/` :

```bash
flutter_rust_bridge_codegen generate   # le pont a de nouvelles fonctions
flutter run -d emulator-5554 --no-enable-impeller
```

**La base de données change de format** : à la première ouverture, les posts et contacts
de test de la 0.1 sont effacés (le compte est gardé). Il faut se ré-ajouter entre appareils.

Première installation : voir `app/installer_flutter.sh`, puis ajouter les autorisations
ci-dessous.

Android, `android/app/src/main/AndroidManifest.xml`, dans `<manifest>` :

```xml
<uses-permission android:name="android.permission.INTERNET"/>
<uses-permission android:name="android.permission.CAMERA"/>
<uses-permission android:name="android.permission.ACCESS_COARSE_LOCATION"/>
```

iOS, `ios/Runner/Info.plist` : `NSCameraUsageDescription`,
`NSLocationWhenInUseUsageDescription`, `NSPhotoLibraryUsageDescription`.

## Limites connues

- Les posts ne sont **pas encore chiffrés** : le crypto-shredding (une clé par post) est
  simulé dans la démo par l'effacement des copies. Idem pour le relais communautaire,
  qui garde ici les posts en clair.
- **Une seule clé par compte** : le nœud perso partage la clé du téléphone. Les sous-clés
  par appareil viendront ensuite.
- Base SQLite **non chiffrée** (SQLCipher prévu).
- **Pas encore de cercles** ni de comptes enfants ; modération par les parrains à venir.
- Le nœud perso et l'hébergement temporaire existent dans le cœur et la démo, mais
  ne sont pas encore branchés dans l'appli mobile et l'outil `noeud`.
- Le parrainage existe dans le cœur, mais son échange entre appareils réels
  (par QR code) reste à brancher dans l'appli.
