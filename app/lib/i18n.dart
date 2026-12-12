// Interface translations (gettext style): the French string is the key, and `t`
// returns it in the current interface language. Same convention as the web demo.
//
// To add a string: write it in French in the code as `t('…')` (or `tf('… {0}', [x])`
// for placeholders), then add one line to `_traductions` with the five other
// languages, in the order of `Langue.values` after French: it, de, gsw, en, es.

import 'dart:io';
import 'dart:ui' show PlatformDispatcher;

import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import 'src/rust/api/reseau.dart' as reseau;

/// The six interface languages, in the same order as `noyau::Langue::TOUTES`.
enum Langue {
  fr('fr', 'Français', 'FR'),
  it('it', 'Italiano', 'IT'),
  de('de', 'Deutsch', 'DE'),
  gsw('gsw', 'Schwiizerdütsch', 'CH-DE'),
  en('en', 'English', 'EN'),
  es('es', 'Español', 'ES');

  const Langue(this.code, this.nomNatif, this.badge);

  /// BCP 47 code, as used by the Rust core (`gsw` for Swiss German).
  final String code;

  /// The language's own name, for pickers.
  final String nomNatif;

  /// Short label shown on post cards.
  final String badge;

  /// Parses a code or a locale tag (`de-CH` → Swiss German). `null` if unknown.
  static Langue? depuisCode(String? code) {
    if (code == null) return null;
    final c = code.trim().toLowerCase().replaceAll('_', '-');
    if (c == 'gsw' || c.startsWith('gsw-') || c == 'de-ch') return Langue.gsw;
    final base = c.split('-').first;
    for (final l in Langue.values) {
      if (l != Langue.gsw && l.code == base) return l;
    }
    return null;
  }
}

/// Current interface language. `MaterialApp` and the root screens listen to it.
final ValueNotifier<Langue> langueUi = ValueNotifier(Langue.fr);

const _fichierLangue = 'langue_interface.txt';

Future<File> _fichier() async =>
    File('${(await getApplicationDocumentsDirectory()).path}/$_fichierLangue');

/// Loads the saved interface language, or derives it from the device locale
/// (de-CH → Swiss German), else French. Works before the account exists.
Future<void> initialiserLangue() async {
  Langue? langue;
  try {
    final f = await _fichier();
    if (await f.exists()) langue = Langue.depuisCode(await f.readAsString());
  } catch (_) {
    // No documents directory or unreadable file: fall back to the device locale.
  }
  langue ??=
      Langue.depuisCode(PlatformDispatcher.instance.locale.toLanguageTag());
  langueUi.value = langue ?? Langue.fr;
}

/// Changes the interface language and saves it. With `compte: true`, it also becomes
/// the account language, so new posts default to it.
Future<void> choisirLangue(Langue langue, {bool compte = false}) async {
  langueUi.value = langue;
  try {
    await (await _fichier()).writeAsString(langue.code);
  } catch (_) {
    // Not saved: the choice still applies for this session.
  }
  if (compte) await reseau.definirLangue(code: langue.code);
}

/// Translates a French interface string into the current language.
String t(String fr) {
  final langue = langueUi.value;
  if (langue == Langue.fr) return fr;
  final ligne = _traductions[fr];
  assert(ligne != null, 'missing translation: $fr');
  assert(ligne == null || ligne.length == 5, 'incomplete translation: $fr');
  return ligne?[langue.index - 1] ?? fr;
}

/// Translates, then replaces `{0}`, `{1}`, … with `valeurs`.
String tf(String fr, List<Object?> valeurs) {
  var texte = t(fr);
  for (var i = 0; i < valeurs.length; i++) {
    texte = texte.replaceAll('{$i}', '${valeurs[i]}');
  }
  return texte;
}

/// App bar button to change the interface language.
class BoutonLangue extends StatelessWidget {
  const BoutonLangue({super.key, this.compte = true});

  /// Also set the account language (only once the account exists).
  final bool compte;

  @override
  Widget build(BuildContext context) {
    return PopupMenuButton<Langue>(
      tooltip: t('Langue de l\'interface'),
      icon: const Icon(Icons.translate),
      initialValue: langueUi.value,
      onSelected: (l) => choisirLangue(l, compte: compte),
      itemBuilder: (_) => [
        for (final l in Langue.values)
          CheckedPopupMenuItem(
              value: l, checked: l == langueUi.value, child: Text(l.nomNatif)),
      ],
    );
  }
}

/// French → [it, de, gsw, en, es].
const Map<String, List<String>> _traductions = {
  // Common
  'Annuler': ['Annulla', 'Abbrechen', 'Abbräche', 'Cancel', 'Cancelar'],
  'Publier': ['Pubblica', 'Veröffentlichen', 'Poschte', 'Publish', 'Publicar'],
  'Langue de l\'interface': [
    'Lingua dell\'interfaccia',
    'Sprache der Oberfläche',
    'Sprach vo de Oberflächi',
    'Interface language',
    'Idioma de la interfaz'
  ],

  // main.dart
  'Erreur au démarrage :\n{0}': [
    'Errore all\'avvio:\n{0}',
    'Fehler beim Start:\n{0}',
    'Fehler bim Starte:\n{0}',
    'Startup error:\n{0}',
    'Error al iniciar:\n{0}'
  ],

  // accueil.dart
  'Profil réactivé : vos posts réapparaissent': [
    'Profilo riattivato: i tuoi post ricompaiono',
    'Profil reaktiviert: deine Posts erscheinen wieder',
    'Profil wieder aktiv: dini Posts chömed wieder',
    'Profile reactivated: your posts are visible again',
    'Perfil reactivado: tus publicaciones vuelven a aparecer'
  ],
  'Profil en pause : personne ne voit plus vos posts': [
    'Profilo in pausa: nessuno vede più i tuoi post',
    'Profil pausiert: niemand sieht deine Posts mehr',
    'Profil pausiert: niemer gseht dini Posts meh',
    'Profile paused: nobody sees your posts any more',
    'Perfil en pausa: ya nadie ve tus publicaciones'
  ],
  '{0} nouveau(x) post(s)': [
    '{0} nuovo/i post',
    '{0} neue(r) Post(s)',
    '{0} neui Posts',
    '{0} new post(s)',
    '{0} publicación(es) nueva(s)'
  ],
  'Synchro : {0}': [
    'Sincronizzazione: {0}',
    'Synchronisierung: {0}',
    'Synchronisiere: {0}',
    'Sync: {0}',
    'Sincronización: {0}'
  ],
  'Profil en pause': [
    'Profilo in pausa',
    'Profil pausiert',
    'Profil pausiert',
    'Profile paused',
    'Perfil en pausa'
  ],
  'Profil actif': [
    'Profilo attivo',
    'Profil aktiv',
    'Profil aktiv',
    'Profile active',
    'Perfil activo'
  ],
  'Contacts et invitation': [
    'Contatti e invito',
    'Kontakte und Einladung',
    'Kontäkt und Iiladig',
    'Contacts and invitation',
    'Contactos e invitación'
  ],
  'Rien pour l\'instant. Ajoutez des proches depuis l\'icône Contacts, puis tirez vers le bas pour synchroniser.':
      [
    'Ancora niente. Aggiungi le persone care dall\'icona Contatti, poi trascina verso il basso per sincronizzare.',
    'Noch nichts da. Füge Nahestehende über das Kontakte-Symbol hinzu und zieh dann nach unten, um zu synchronisieren.',
    'Bis jetzt nüüt. Füeg dini Liebschte über s Kontäkt-Symbol hinzue und zieh dänn abe zum Synchronisiere.',
    'Nothing yet. Add people close to you from the Contacts icon, then pull down to sync.',
    'Nada por ahora. Añade a tus allegados desde el icono Contactos y luego desliza hacia abajo para sincronizar.'
  ],
  'Aucune publication dans les langues choisies.': [
    'Nessuna pubblicazione nelle lingue scelte.',
    'Keine Beiträge in den gewählten Sprachen.',
    'Kei Biiträg i de gwählte Sprache.',
    'No posts in the selected languages.',
    'No hay publicaciones en los idiomas elegidos.'
  ],
  'Filtrer par langue': [
    'Filtra per lingua',
    'Nach Sprache filtern',
    'Nach Sprach filtere',
    'Filter by language',
    'Filtrar por idioma'
  ],
  'Toutes les langues': [
    'Tutte le lingue',
    'Alle Sprachen',
    'Alli Sprache',
    'All languages',
    'Todos los idiomas'
  ],
  'Appliquer': ['Applica', 'Anwenden', 'Aawände', 'Apply', 'Aplicar'],

  // carte_post.dart
  'à l\'instant': [
    'adesso',
    'gerade eben',
    'grad äbe',
    'just now',
    'ahora mismo'
  ],
  'il y a {0} min': [
    '{0} min fa',
    'vor {0} Min.',
    'vor {0} Min.',
    '{0} min ago',
    'hace {0} min'
  ],
  'il y a {0} h': [
    '{0} h fa',
    'vor {0} Std.',
    'vor {0} Std.',
    '{0} h ago',
    'hace {0} h'
  ],
  'expire dans {0} j': [
    'scade tra {0} g',
    'läuft in {0} T. ab',
    'lauft in {0} Täg ab',
    'expires in {0} d',
    'caduca en {0} d'
  ],
  'expire dans {0} h': [
    'scade tra {0} h',
    'läuft in {0} Std. ab',
    'lauft in {0} Std. ab',
    'expires in {0} h',
    'caduca en {0} h'
  ],
  'Modifier le post': [
    'Modifica il post',
    'Post bearbeiten',
    'Post bearbeite',
    'Edit post',
    'Editar publicación'
  ],
  'Enregistrer': ['Salva', 'Speichern', 'Spichere', 'Save', 'Guardar'],
  'Modifié : la nouvelle version remplace l\'ancienne partout': [
    'Modificato: la nuova versione sostituisce ovunque la precedente',
    'Bearbeitet: Die neue Version ersetzt überall die alte',
    'Bearbeitet: Di neu Version ersetzt überall di alt',
    'Edited: the new version replaces the old one everywhere',
    'Editado: la nueva versión sustituye a la anterior en todas partes'
  ],
  '↻ Relayé par {0}': [
    '↻ Condiviso da {0}',
    '↻ Weitergeleitet von {0}',
    '↻ Wiitergleitet vo {0}',
    '↻ Relayed by {0}',
    '↻ Compartido por {0}'
  ],
  '« {0} »': ['«{0}»', '«{0}»', '«{0}»', '“{0}”', '«{0}»'],
  'Vous': ['Tu', 'Du', 'Du', 'You', 'Tú'],
  'L\'auteur n\'autorise pas le relais': [
    'L\'autore non consente la condivisione',
    'Weiterleiten ist nicht erlaubt',
    'Wiiterleite isch nöd erlaubt',
    'The author does not allow relaying',
    'El autor no permite compartirlo'
  ],
  'Pour : {0}': ['Per: {0}', 'Für: {0}', 'Für: {0}', 'For: {0}', 'Para: {0}'],
  'Modifié': ['Modificato', 'Bearbeitet', 'Bearbeitet', 'Edited', 'Editado'],
  'Relayer': ['Condividi', 'Weiterleiten', 'Wiiterleite', 'Relay', 'Compartir'],
  'Relayé vers vos contacts': [
    'Condiviso con i tuoi contatti',
    'An deine Kontakte weitergeleitet',
    'A dini Kontäkt wiitergleitet',
    'Relayed to your contacts',
    'Compartido con tus contactos'
  ],
  'Retirer de la vitrine': [
    'Togli dalla vetrina',
    'Aus dem Schaufenster nehmen',
    'Us em Schaufänschter neh',
    'Remove from showcase',
    'Quitar del escaparate'
  ],
  'Vitrine': [
    'Vetrina',
    'Schaufenster',
    'Schaufänschter',
    'Showcase',
    'Escaparate'
  ],
  'Retiré de la vitrine : il expirera': [
    'Tolto dalla vetrina: scadrà',
    'Aus dem Schaufenster genommen: Er läuft ab',
    'Us em Schaufänschter gnoh: Er lauft ab',
    'Removed from showcase: it will expire',
    'Quitado del escaparate: caducará'
  ],
  'En vitrine : il n\'expirera pas': [
    'In vetrina: non scadrà',
    'Im Schaufenster: Er läuft nicht ab',
    'Im Schaufänschter: Er lauft nöd ab',
    'In showcase: it will not expire',
    'En el escaparate: no caducará'
  ],
  'Masqué : ses posts ne s\'affichent plus': [
    'Nascosto: i suoi post non vengono più mostrati',
    'Ausgeblendet: Posts dieser Person erscheinen nicht mehr',
    'Usbländet: Posts vo dere Person chömed nüme',
    'Hidden: their posts no longer show',
    'Ocultado: sus publicaciones ya no se muestran'
  ],
  'Masquer': ['Nascondi', 'Ausblenden', 'Usblände', 'Hide', 'Ocultar'],
  'Modifier': ['Modifica', 'Bearbeiten', 'Bearbeite', 'Edit', 'Editar'],
  'Réactivé': [
    'Riattivato',
    'Reaktiviert',
    'Wieder aktiv',
    'Reactivated',
    'Reactivado'
  ],
  'Suspendu : il disparaît chez les autres': [
    'Sospeso: scompare per gli altri',
    'Ausgesetzt: Er verschwindet bei den anderen',
    'Usgsetzt: Er verschwindet bi de andere',
    'Suspended: it disappears for others',
    'Suspendido: desaparece para los demás'
  ],
  'Réactiver': [
    'Riattiva',
    'Reaktivieren',
    'Wieder aktiviere',
    'Reactivate',
    'Reactivar'
  ],
  'Suspendre': ['Sospendi', 'Aussetzen', 'Ussetze', 'Suspend', 'Suspender'],
  'Supprimé, partout': [
    'Eliminato, ovunque',
    'Gelöscht, überall',
    'Glöscht, überall',
    'Deleted, everywhere',
    'Eliminado, en todas partes'
  ],
  'Retirer mon relais': [
    'Ritira la mia condivisione',
    'Meine Weiterleitung zurückziehen',
    'Mini Wiiterleitig zruggzieh',
    'Withdraw my relay',
    'Retirar lo que compartí'
  ],
  'Supprimer': ['Elimina', 'Löschen', 'Lösche', 'Delete', 'Eliminar'],
  // States computed by the Rust core (PostVue.etat), translated here.
  'Suspendu : invisible pour les autres': [
    'Sospeso: invisibile per gli altri',
    'Ausgesetzt: für andere unsichtbar',
    'Usgsetzt: für anderi unsichtbar',
    'Suspended: invisible to others',
    'Suspendido: invisible para los demás'
  ],
  'Signalé : en examen par vos parrains': [
    'Segnalato: in esame dai tuoi padrini',
    'Gemeldet: wird von deinen Paten geprüft',
    'Gmäldet: wird vo dine Götti prüeft',
    'Reported: under review by your sponsors',
    'Denunciado: en revisión por tus padrinos'
  ],
  'Langue : {0}': [
    'Lingua: {0}',
    'Sprache: {0}',
    'Sprach: {0}',
    'Language: {0}',
    'Idioma: {0}'
  ],

  // contacts.dart
  '{0} ajouté(e)': [
    '{0} aggiunto/a',
    '{0} hinzugefügt',
    '{0} hinzuegfüegt',
    '{0} added',
    '{0} añadido/a'
  ],
  'Invitation refusée : {0}': [
    'Invito rifiutato: {0}',
    'Einladung abgelehnt: {0}',
    'Iiladig abglehnt: {0}',
    'Invitation rejected: {0}',
    'Invitación rechazada: {0}'
  ],
  'Coller une invitation': [
    'Incolla un invito',
    'Einladung einfügen',
    'Iiladig iifüege',
    'Paste an invitation',
    'Pegar una invitación'
  ],
  'Ajouter': ['Aggiungi', 'Hinzufügen', 'Hinzuefüege', 'Add', 'Añadir'],
  'Contacts': ['Contatti', 'Kontakte', 'Kontäkt', 'Contacts', 'Contactos'],
  'Mon invitation': [
    'Il mio invito',
    'Meine Einladung',
    'Mini Iiladig',
    'My invitation',
    'Mi invitación'
  ],
  'Faites scanner ce code par un proche que vous rencontrez.': [
    'Fai scansionare questo codice a una persona cara che incontri.',
    'Lass diesen Code von einer nahestehenden Person scannen, die du triffst.',
    'Lah dä Code vo öpperem us dim Umfeld scanne, wo du triffsch.',
    'Have someone close to you scan this code when you meet.',
    'Pide a un allegado con quien te encuentres que escanee este código.'
  ],
  'Erreur : {0}\nRéessayer': [
    'Errore: {0}\nRiprova',
    'Fehler: {0}\nErneut versuchen',
    'Fehler: {0}\nNomal probiere',
    'Error: {0}\nTry again',
    'Error: {0}\nReintentar'
  ],
  'Copier mon invitation': [
    'Copia il mio invito',
    'Meine Einladung kopieren',
    'Mini Iiladig kopiere',
    'Copy my invitation',
    'Copiar mi invitación'
  ],
  'Scanner': ['Scansiona', 'Scannen', 'Scanne', 'Scan', 'Escanear'],
  'Coller': ['Incolla', 'Einfügen', 'Iifüege', 'Paste', 'Pegar'],
  'Mes contacts ({0})': [
    'I miei contatti ({0})',
    'Meine Kontakte ({0})',
    'Mini Kontäkt ({0})',
    'My contacts ({0})',
    'Mis contactos ({0})'
  ],
  'à {0} km': [
    'a {0} km',
    '{0} km entfernt',
    '{0} km wiit wäg',
    '{0} km away',
    'a {0} km'
  ],
  'profil en pause': [
    'profilo in pausa',
    'Profil pausiert',
    'Profil pausiert',
    'profile paused',
    'perfil en pausa'
  ],
  'Groupe': ['Gruppo', 'Gruppe', 'Gruppe', 'Group', 'Grupo'],
  // Group names (the French name is the identifier sent to the core).
  'Famille': ['Famiglia', 'Familie', 'Familie', 'Family', 'Familia'],
  'Pro': ['Lavoro', 'Beruf', 'Gschäft', 'Work', 'Trabajo'],
  'Voisins': ['Vicini', 'Nachbarn', 'Nachbere', 'Neighbours', 'Vecinos'],
  'Connaissances': [
    'Conoscenti',
    'Bekannte',
    'Bekannti',
    'Acquaintances',
    'Conocidos'
  ],
  'Scanner une invitation': [
    'Scansiona un invito',
    'Einladung scannen',
    'Iiladig scanne',
    'Scan an invitation',
    'Escanear una invitación'
  ],

  'Lampe': ['Torcia', 'Taschenlampe', 'Täschelampe', 'Torch', 'Linterna'],
  'Changer de caméra': [
    'Cambia fotocamera',
    'Kamera wechseln',
    'Kamera wächsle',
    'Switch camera',
    'Cambiar de cámara'
  ],
  "La caméra n'est pas autorisée. Autorisez-la dans les réglages du téléphone, ou utilisez « Coller ».": [
    'La fotocamera non è autorizzata. Autorizzala nelle impostazioni del telefono, oppure usa «Incolla».',
    'Die Kamera ist nicht erlaubt. Erlauben Sie sie in den Telefoneinstellungen oder verwenden Sie «Einfügen».',
    'D Kamera isch nöd erlaubt. Erlaub sie i de Iistellige vom Telefon, oder bruuch «Iifüege».',
    'The camera is not allowed. Allow it in the phone settings, or use “Paste”.',
    'La cámara no está autorizada. Autorízala en los ajustes del teléfono o usa «Pegar».'
  ],
  'La caméra ne démarre pas : {0}': [
    'La fotocamera non si avvia: {0}',
    'Die Kamera startet nicht: {0}',
    'D Kamera startet nöd: {0}',
    'The camera does not start: {0}',
    'La cámara no arranca: {0}'
  ],
  "Visez le code de l'autre téléphone, à 20–30 cm.": [
    "Inquadra il codice dell'altro telefono, a 20–30 cm.",
    'Richten Sie die Kamera auf den Code des anderen Telefons, 20–30 cm entfernt.',
    'Ziel uf de Code vom andere Telefon, 20–30 cm wiit weg.',
    "Point at the other phone's code, 20–30 cm away.",
    'Apunta al código del otro teléfono, a 20–30 cm.'
  ],
  "Ce n'est pas le bon code Tilo.": [
    'Non è il codice Tilo giusto.',
    'Das ist nicht der richtige Tilo-Code.',
    'Das isch nöd de richtig Tilo-Code.',
    'This is not the right Tilo code.',
    'No es el código de Tilo correcto.'
  ],

  // noeud_perso.dart
  'Nœud perso': ['Nodo personale', 'Persönlicher Knoten', 'Persönliche Chnote', 'Personal node', 'Nodo personal'],
  'Nœud perso appairé.': [
    'Nodo personale associato.',
    'Persönlicher Knoten gekoppelt.',
    'Persönliche Chnote verbunde.',
    'Personal node paired.',
    'Nodo personal vinculado.'
  ],
  'Appairage impossible : {0}': [
    'Associazione impossibile: {0}',
    'Kopplung nicht möglich: {0}',
    'Verbinde nöd möglich: {0}',
    'Pairing failed: {0}',
    'No se pudo vincular: {0}'
  ],
  'Scanner le code du nœud': [
    'Scansiona il codice del nodo',
    'Code des Knotens scannen',
    'Code vom Chnote scanne',
    "Scan the node's code",
    'Escanear el código del nodo'
  ],
  'Coller le code du nœud': [
    'Incolla il codice del nodo',
    'Code des Knotens einfügen',
    'Code vom Chnote iifüege',
    "Paste the node's code",
    'Pegar el código del nodo'
  ],
  'Appairer': ['Associa', 'Koppeln', 'Verbinde', 'Pair', 'Vincular'],
  "Un petit ordinateur toujours allumé chez vous (Raspberry Pi, vieux PC) qui sert vos publications et récupère celles de vos proches pendant que votre téléphone dort. Il porte votre identité : ne l'appairez que chez vous.": [
    "Un piccolo computer sempre acceso a casa tua (Raspberry Pi, vecchio PC) che serve le tue pubblicazioni e raccoglie quelle dei tuoi cari mentre il telefono dorme. Porta la tua identità: associalo solo a casa tua.",
    'Ein kleiner, immer eingeschalteter Computer bei Ihnen zu Hause (Raspberry Pi, alter PC), der Ihre Beiträge verteilt und die Ihrer Nächsten abholt, während Ihr Telefon schläft. Er trägt Ihre Identität: koppeln Sie ihn nur bei Ihnen zu Hause.',
    'En chliine Computer, wo dihei immer lauft (Raspberry Pi, alte PC), wo dini Biiträg verteilt und die vo dine Liebschte abholt, während dis Telefon schlaft. Er treit dini Identität: verbind en nume dihei.',
    'A small, always-on computer at home (Raspberry Pi, old PC) that serves your posts and fetches your close ones\' posts while your phone sleeps. It carries your identity: only pair it at home.',
    'Un pequeño ordenador siempre encendido en casa (Raspberry Pi, PC viejo) que sirve tus publicaciones y recoge las de tus allegados mientras tu teléfono duerme. Lleva tu identidad: vincúlalo solo en casa.'
  ],
  'Nœud perso actif': ['Nodo personale attivo', 'Persönlicher Knoten aktiv', 'Persönliche Chnote aktiv', 'Personal node active', 'Nodo personal activo'],
  'Ne plus utiliser ce nœud': [
    'Non usare più questo nodo',
    'Diesen Knoten nicht mehr verwenden',
    'Dä Chnote nümm bruuche',
    'Stop using this node',
    'Dejar de usar este nodo'
  ],
  'Sur le nœud, lancez « noeud --dossier ~/tilo appairer », puis scannez le code affiché.': [
    'Sul nodo, esegui «noeud --dossier ~/tilo appairer», poi scansiona il codice mostrato.',
    'Starten Sie auf dem Knoten «noeud --dossier ~/tilo appairer» und scannen Sie dann den angezeigten Code.',
    'Start uf em Chnote «noeud --dossier ~/tilo appairer» und scann dänn de Code, wo aazeigt wird.',
    'On the node, run “noeud --dossier ~/tilo appairer”, then scan the code it shows.',
    'En el nodo, ejecuta «noeud --dossier ~/tilo appairer» y escanea el código que aparece.'
  ],

  // creation_compte.dart
  'Activez la localisation pour définir votre zone.': [
    'Attiva la localizzazione per definire la tua zona.',
    'Aktiviere die Standortbestimmung, um deine Zone festzulegen.',
    'Schalt de Standort ii, demit dini Zone feschtgleit werde chan.',
    'Turn on location to set your area.',
    'Activa la ubicación para definir tu zona.'
  ],
  'Sans localisation, impossible de définir votre zone.': [
    'Senza localizzazione è impossibile definire la tua zona.',
    'Ohne Standort kann deine Zone nicht festgelegt werden.',
    'Ohni Standort chan dini Zone nöd feschtgleit werde.',
    'Without location, your area cannot be set.',
    'Sin ubicación es imposible definir tu zona.'
  ],
  'Position introuvable. Réessayez à l\'extérieur ou vérifiez la localisation.':
      [
    'Posizione non trovata. Riprova all\'aperto o controlla la localizzazione.',
    'Position nicht gefunden. Versuche es draussen erneut oder prüfe die Standortbestimmung.',
    'Position nöd gfunde. Probiers dusse nomal oder lueg de Standort aa.',
    'Position not found. Try again outdoors or check location settings.',
    'Posición no encontrada. Inténtalo al aire libre o revisa la ubicación.'
  ],
  'Bienvenue': [
    'Benvenuto',
    'Willkommen',
    'Willkomme',
    'Welcome',
    'Bienvenido'
  ],
  'Ici, chacun utilise son vrai nom. Votre position sert seulement à calculer une zone d\'environ 5 km : la position exacte n\'est jamais enregistrée ni partagée.':
      [
    'Qui ognuno usa il proprio vero nome. La tua posizione serve solo a calcolare una zona di circa 5 km: la posizione esatta non viene mai salvata né condivisa.',
    'Hier verwendet jede Person ihren echten Namen. Dein Standort dient nur dazu, eine Zone von etwa 5 km zu berechnen: Die genaue Position wird nie gespeichert oder geteilt.',
    'Da bruucht jedi Person ihre richtig Name. Din Standort wird nur bruucht, zum e Zone vo öppe 5 km uszrächne: Di genau Position wird nie gspeicheret oder teilt.',
    'Here, everyone uses their real name. Your location is only used to compute an area of about 5 km: your exact position is never stored or shared.',
    'Aquí cada uno usa su nombre real. Tu ubicación solo sirve para calcular una zona de unos 5 km: la posición exacta nunca se guarda ni se comparte.'
  ],
  'Prénom et nom': [
    'Nome e cognome',
    'Vor- und Nachname',
    'Vor- und Nachname',
    'First and last name',
    'Nombre y apellido'
  ],
  'Créer mon compte': [
    'Crea il mio account',
    'Mein Konto erstellen',
    'Mis Konto erstelle',
    'Create my account',
    'Crear mi cuenta'
  ],

  // rediger.dart
  '{0} km à la ronde': [
    '{0} km intorno',
    '{0} km im Umkreis',
    '{0} km im Umkreis',
    '{0} km around',
    '{0} km a la redonda'
  ],
  'Tous mes contacts': [
    'Tutti i miei contatti',
    'Alle meine Kontakte',
    'Alli mini Kontäkt',
    'All my contacts',
    'Todos mis contactos'
  ],
  'Nouveau post': [
    'Nuovo post',
    'Neuer Post',
    'Neue Post',
    'New post',
    'Nueva publicación'
  ],
  'Quoi de neuf ? Les #hashtags aident à retrouver vos posts.': [
    'Che novità? Gli #hashtag aiutano a ritrovare i tuoi post.',
    'Was gibt es Neues? #Hashtags helfen, deine Posts wiederzufinden.',
    'Was gits Neus? #Hashtags hälfed, dini Posts wieder z finde.',
    'What\'s new? #hashtags help find your posts again.',
    '¿Qué hay de nuevo? Los #hashtags ayudan a encontrar tus publicaciones.'
  ],
  'Ajouter une image ou un GIF': [
    'Aggiungi un\'immagine o una GIF',
    'Bild oder GIF hinzufügen',
    'Bild oder GIF hinzuefüege',
    'Add an image or a GIF',
    'Añadir una imagen o un GIF'
  ],
  '{0} — sera allégé automatiquement': [
    '{0} — verrà alleggerito automaticamente',
    '{0} — wird automatisch verkleinert',
    '{0} — wird automatisch verchliineret',
    '{0} — will be shrunk automatically',
    '{0} — se aligerará automáticamente'
  ],
  'Qui le voit ?': [
    'Chi lo vede?',
    'Wer sieht es?',
    'Wer gseht en?',
    'Who sees it?',
    '¿Quién lo ve?'
  ],
  'Niveau 1': ['Livello 1', 'Stufe 1', 'Stufe 1', 'Level 1', 'Nivel 1'],
  'Jusqu\'au 2': [
    'Fino al 2',
    'Bis Stufe 2',
    'Bis Stufe 2',
    'Up to 2',
    'Hasta el 2'
  ],
  'Jusqu\'au 3': [
    'Fino al 3',
    'Bis Stufe 3',
    'Bis Stufe 3',
    'Up to 3',
    'Hasta el 3'
  ],
  'À la ronde': [
    'Intorno',
    'Im Umkreis',
    'Im Umkreis',
    'Nearby',
    'A la redonda'
  ],
  'Publier aussi sur un sujet public (ex. rust, jardin)': [
    'Pubblica anche su un tema pubblico (es. rust, giardino)',
    'Auch in einem öffentlichen Thema veröffentlichen (z. B. rust, garten)',
    'Au imene öffentliche Thema poschte (z. B. rust, garte)',
    'Also publish on a public topic (e.g. rust, garden)',
    'Publicar también en un tema público (p. ej. rust, jardín)'
  ],
  'Destinataires : {0}': [
    'Destinatari: {0}',
    'Empfänger: {0}',
    'Empfänger: {0}',
    'Recipients: {0}',
    'Destinatarios: {0}'
  ],
  'Autoriser le relais': [
    'Consenti la condivisione',
    'Weiterleiten erlauben',
    'Wiiterleite erlaube',
    'Allow relaying',
    'Permitir compartir'
  ],
  'Réservé à des groupes : pas de relais': [
    'Riservato a gruppi: nessuna condivisione',
    'Nur für Gruppen: kein Weiterleiten',
    'Nur für Gruppe: kei Wiiterleite',
    'Restricted to groups: no relaying',
    'Reservado a grupos: no se puede compartir'
  ],
  'Vos contacts pourront le relayer plus loin': [
    'I tuoi contatti potranno condividerlo oltre',
    'Deine Kontakte können ihn weiterleiten',
    'Dini Kontäkt chönd en wiiterleite',
    'Your contacts can relay it further',
    'Tus contactos podrán compartirlo más allá'
  ],
  'Langue de la publication': [
    'Lingua della pubblicazione',
    'Sprache des Beitrags',
    'Sprach vom Biitrag',
    'Post language',
    'Idioma de la publicación'
  ],
};
