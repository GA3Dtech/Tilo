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

import 'i18n_points.dart';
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
  final ligne = _traductions[fr] ?? traductionsPoints[fr];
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
  'Rien pour l\'instant. Ajoutez des proches depuis l\'onglet Réseau, puis tirez vers le bas pour synchroniser.':
      [
    'Ancora niente. Aggiungi le persone care dalla scheda Rete, poi trascina verso il basso per sincronizzare.',
    'Noch nichts da. Füge Nahestehende über den Reiter Netzwerk hinzu und zieh dann nach unten, um zu synchronisieren.',
    'Bis jetzt nüüt. Füeg dini Liebschte über de Reiter Netzwärch hinzue und zieh dänn abe zum Synchronisiere.',
    'Nothing yet. Add people close to you from the Network tab, then pull down to sync.',
    'Nada por ahora. Añade a tus allegados desde la pestaña Red y luego desliza hacia abajo para sincronizar.'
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

  // journal.dart, moi.dart
  'Journal de synchro': ['Registro di sincronizzazione', 'Sync-Protokoll', 'Sync-Protokoll', 'Sync journal', 'Registro de sincronización'],
  'Journal copié.': ['Registro copiato.', 'Protokoll kopiert.', 'Protokoll kopiert.', 'Journal copied.', 'Registro copiado.'],
  'Synchroniser maintenant': ['Sincronizza ora', 'Jetzt synchronisieren', 'Jetzt synchronisiere', 'Sync now', 'Sincronizar ahora'],
  "Aucune synchro pour l'instant.": [
    'Nessuna sincronizzazione per ora.',
    'Noch keine Synchronisierung.',
    'No kei Synchronisierig.',
    'No sync yet.',
    'Aún no hay sincronización.'
  ],
  'Pour les tests : ce que chaque synchro a fait.': [
    'Per i test: cosa ha fatto ogni sincronizzazione.',
    'Für Tests: was jede Synchronisierung gemacht hat.',
    'Für Tests: was jedi Synchronisierig gmacht het.',
    'For testing: what each sync did.',
    'Para pruebas: lo que hizo cada sincronización.'
  ],
  'Un appareil chez vous qui prend le relais quand le téléphone dort.': [
    'Un dispositivo a casa tua che subentra quando il telefono dorme.',
    'Ein Gerät bei Ihnen zu Hause, das übernimmt, wenn das Telefon schläft.',
    'Es Grät dihei, wo übernimmt, wenn s Telefon schlaft.',
    'A device at home that takes over while your phone sleeps.',
    'Un dispositivo en casa que toma el relevo cuando el teléfono duerme.'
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

  // Navigation and Me (navigation.dart, moi.dart)
  'Fil': [
    'Flusso',
    'Feed',
    'Feed',
    'Feed',
    'Muro'
  ],
  'Moi': [
    'Io',
    'Ich',
    'Ich',
    'Me',
    'Yo'
  ],
  'Personne ne voit vos posts ni votre profil.': [
    'Nessuno vede i tuoi post né il tuo profilo.',
    'Niemand sieht Ihre Beiträge oder Ihr Profil.',
    'Niemer gseht dini Biiträg oder dis Profil.',
    'Nobody sees your posts or your profile.',
    'Nadie ve tus publicaciones ni tu perfil.'
  ],
  'Réseau': [
    'Rete',
    'Netz',
    'Netz',
    'Network',
    'Red'
  ],
  'Un geste suffit pour tout masquer, et tout revient ensuite.': [
    'Basta un gesto per nascondere tutto, e poi tutto ritorna.',
    'Eine Geste genügt, um alles auszublenden, danach ist alles wieder da.',
    'Ei Geste längt, zum alles uusblände, und nachher isch alles wieder da.',
    'One tap hides everything, and it all comes back afterwards.',
    'Basta un gesto para ocultarlo todo, y luego todo vuelve.'
  ],
  'Zone {0} · clé {1}': [
    'Zona {0} · chiave {1}',
    'Zone {0} · Schlüssel {1}',
    'Zone {0} · Schlüssel {1}',
    'Area {0} · key {1}',
    'Zona {0} · clave {1}'
  ],

  // Direct messages (messages.dart)
  'Aucun message': [
    'Nessun messaggio',
    'Keine Nachricht',
    'Kei Nachricht',
    'No messages',
    'Ningún mensaje'
  ],
  'Envoyer': [
    'Invia',
    'Senden',
    'Schicke',
    'Send',
    'Enviar'
  ],
  'Les messages partent à la prochaine synchronisation avec cette personne.': [
    'I messaggi partono alla prossima sincronizzazione con questa persona.',
    'Nachrichten gehen bei der nächsten Synchronisierung mit dieser Person raus.',
    'D Nachrichte gönd bi de nächschte Synchronisierig mit dere Person use.',
    'Messages go out at the next sync with this person.',
    'Los mensajes salen en la próxima sincronización con esta persona.'
  ],
  'Messages': [
    'Messaggi',
    'Nachrichten',
    'Nachrichte',
    'Messages',
    'Mensajes'
  ],
  'Pas encore de contacts : ajoutez des proches depuis l\'onglet Réseau pour leur écrire.': [
    'Ancora nessun contatto: aggiungi le persone care dalla scheda Rete per scrivere loro.',
    'Noch keine Kontakte: Füge Nahestehende über den Reiter Netzwerk hinzu, um ihnen zu schreiben.',
    'No kei Kontäkt: Füeg dini Liebschte über de Reiter Netzwärch hinzue, zum ene schriibe.',
    'No contacts yet: add people close to you from the Network tab to write to them.',
    'Aún no tienes contactos: añade a tus allegados desde la pestaña Red para escribirles.'
  ],
  'Votre message…': [
    'Il tuo messaggio…',
    'Deine Nachricht…',
    'Dini Nachricht…',
    'Your message…',
    'Tu mensaje…'
  ],

  // Score (score.dart)
  'Article': [
    'Articolo',
    'Artikel',
    'Artikel',
    'Article',
    'Artículo'
  ],
  'Compte bloqué jusqu\'au {0}.': [
    'Account bloccato fino al {0}.',
    'Konto gesperrt bis {0}.',
    'Konto gsperrt bis {0}.',
    'Account blocked until {0}.',
    'Cuenta bloqueada hasta el {0}.'
  ],
  'Discussion': [
    'Discussione',
    'Diskussion',
    'Diskussion',
    'Discussion',
    'Debate'
  ],
  'Débloqué au palier « {0} » : encore {1} points. On peut plus quand on fait bien.': [
    'Si sblocca al livello «{0}»: mancano {1} punti. Chi agisce bene può fare di più.',
    'Ab der Stufe «{0}» freigeschaltet: noch {1} Punkte. Wer es gut macht, darf mehr.',
    'Ab de Stuefe «{0}» freigschaltet: no {1} Pünkt. Wer s guet macht, darf meh.',
    'Unlocked at the “{0}” tier: {1} points to go. You can do more when you do well.',
    'Se desbloquea en el nivel «{0}»: faltan {1} puntos. Quien lo hace bien puede hacer más.'
  ],
  'En sursis': [
    'In prova',
    'Auf Bewährung',
    'Uf Bewährig',
    'On probation',
    'En periodo de prueba'
  ],
  'Encore {0} sur {1} cette semaine. À utiliser avec réflexion.': [
    'Ancora {0} su {1} questa settimana. Da usare con giudizio.',
    'Noch {0} von {1} diese Woche. Mit Bedacht nutzen.',
    'No {0} vo {1} die Wuche. Mit Bedacht bruuche.',
    '{0} of {1} left this week. Use them thoughtfully.',
    'Quedan {0} de {1} esta semana. Úsalos con cabeza.'
  ],
  'Grand tilleul': [
    'Grande tiglio',
    'Grosse Linde',
    'Grossi Linde',
    'Great linden',
    'Gran tilo'
  ],
  'Jeune tilleul': [
    'Giovane tiglio',
    'Junge Linde',
    'Jungi Linde',
    'Young linden',
    'Tilo joven'
  ],
  'Le score monte avec une participation régulière (10 points par jour au plus) et quand on vous parraine ; il baisse si un post est retiré après un signalement.': [
    'Il punteggio sale con una partecipazione regolare (al massimo 10 punti al giorno) e quando qualcuno ti fa da garante; scende se un post viene ritirato dopo una segnalazione.',
    'Der Punktestand steigt mit regelmässiger Teilnahme (höchstens 10 Punkte pro Tag) und wenn jemand für dich bürgt; er sinkt, wenn ein Beitrag nach einer Meldung entfernt wird.',
    'De Punktestand gaht ufe mit regelmässigem Mitmache (höchschtens 10 Pünkt pro Tag) und wänn öpper für dich bürgt; er gaht abe, wänn en Biitrag nach ere Meldig entfernt wird.',
    'Your score rises with regular participation (at most 10 points a day) and when someone sponsors you; it drops if a post is removed after a report.',
    'La puntuación sube con una participación regular (10 puntos al día como máximo) y cuando alguien te avala; baja si se retira una publicación tras una denuncia.'
  ],
  'Les paliers': [
    'I livelli',
    'Die Stufen',
    'D Stuefe',
    'The tiers',
    'Los niveles'
  ],
  'Palier le plus haut atteint.': [
    'Livello più alto raggiunto.',
    'Höchste Stufe erreicht.',
    'Höchschti Stuefe erreicht.',
    'Highest tier reached.',
    'Nivel más alto alcanzado.'
  ],
  'Post': [
    'Post',
    'Beitrag',
    'Biitrag',
    'Post',
    'Publicación'
  ],
  'Pousse': [
    'Germoglio',
    'Spross',
    'Schössling',
    'Sprout',
    'Brote'
  ],
  'Prochain palier : « {0} » à {1} points.': [
    'Prossimo livello: «{0}» a {1} punti.',
    'Nächste Stufe: «{0}» ab {1} Punkten.',
    'Nächschti Stuefe: «{0}» ab {1} Pünkt.',
    'Next tier: “{0}” at {1} points.',
    'Próximo nivel: «{0}» con {1} puntos.'
  ],
  'Quota atteint : {0} par semaine à votre palier.': [
    'Quota raggiunta: {0} a settimana al tuo livello.',
    'Kontingent erreicht: {0} pro Woche auf Ihrer Stufe.',
    'Kontingent erreicht: {0} pro Wuche uf dinere Stuefe.',
    'Quota reached: {0} a week at your tier.',
    'Cupo alcanzado: {0} por semana en tu nivel.'
  ],
  'Sanctions': [
    'Sanzioni',
    'Sanktionen',
    'Sanktione',
    'Sanctions',
    'Sanciones'
  ],
  'Score d\'expérience': [
    'Punteggio di esperienza',
    'Erfahrungspunkte',
    'Erfahrigspünkt',
    'Experience score',
    'Puntuación de experiencia'
  ],
  'Tilleul': [
    'Tiglio',
    'Linde',
    'Linde',
    'Linden',
    'Tilo'
  ],
  'Vitrine : {0} sur {1} places utilisées.': [
    'Vetrina: {0} posti usati su {1}.',
    'Schaufenster: {0} von {1} Plätzen belegt.',
    'Schaufänschter: {0} vo {1} Plätz bruucht.',
    'Showcase: {0} of {1} places used.',
    'Escaparate: {0} de {1} huecos usados.'
  ],
  'Votation': [
    'Votazione',
    'Abstimmung',
    'Abstimmig',
    'Votation',
    'Votación'
  ],
  '{0} article(s) par semaine': [
    '{0} articolo/i a settimana',
    '{0} Artikel pro Woche',
    '{0} Artikel pro Wuche',
    '{0} article(s) a week',
    '{0} artículo(s) por semana'
  ],
  '{0} discussion(s) par semaine': [
    '{0} discussione/i a settimana',
    '{0} Diskussion(en) pro Woche',
    '{0} Diskussion(e) pro Wuche',
    '{0} discussion(s) a week',
    '{0} debate(s) por semana'
  ],
  '{0} places en vitrine': [
    '{0} posti in vetrina',
    '{0} Plätze im Schaufenster',
    '{0} Plätz im Schaufänschter',
    '{0} showcase places',
    '{0} huecos en el escaparate'
  ],
  '{0} points': [
    '{0} punti',
    '{0} Punkte',
    '{0} Pünkt',
    '{0} points',
    '{0} puntos'
  ],
  '{0} votation(s) par semaine': [
    '{0} votazione/i a settimana',
    '{0} Abstimmung(en) pro Woche',
    '{0} Abstimmig(e) pro Wuche',
    '{0} votation(s) a week',
    '{0} votación(es) por semana'
  ],
  '{0} · dès {1} points': [
    '{0} · da {1} punti',
    '{0} · ab {1} Punkten',
    '{0} · ab {1} Pünkt',
    '{0} · from {1} points',
    '{0} · desde {1} puntos'
  ],
  '{0} · score négatif': [
    '{0} · punteggio negativo',
    '{0} · negativer Punktestand',
    '{0} · negative Punktestand',
    '{0} · negative score',
    '{0} · puntuación negativa'
  ],

  // Advanced publications (rediger.dart, corps_genre.dart)
  'Ajouter une réponse possible': [
    'Aggiungi una risposta possibile',
    'Antwortmöglichkeit hinzufügen',
    'Mögligi Antwort hinzuefüege',
    'Add an option',
    'Añadir una opción'
  ],
  'Durée': [
    'Durata',
    'Dauer',
    'Duur',
    'Duration',
    'Duración'
  ],
  'Lancez la discussion : votre question ou votre idée.': [
    'Avvia la discussione: la tua domanda o la tua idea.',
    'Starten Sie die Diskussion: Ihre Frage oder Idee.',
    'Fang d Diskussion aa: dini Frog oder dini Idee.',
    'Start the discussion: your question or your idea.',
    'Abre el debate: tu pregunta o tu idea.'
  ],
  'Les résultats s\'affichent à la clôture : chacun vote sans suivre la foule.': [
    'I risultati appaiono alla chiusura: ognuno vota senza seguire la folla.',
    'Die Ergebnisse erscheinen beim Abschluss: Alle stimmen ab, ohne der Masse zu folgen.',
    'D Resultat chömed erscht am Schluss: Jedi und jede stimmt ab, ohni em Huufe nochezlaufe.',
    'Results appear when it closes: everyone votes without following the crowd.',
    'Los resultados aparecen al cierre: cada cual vota sin seguir a la multitud.'
  ],
  'Lire la suite': [
    'Continua a leggere',
    'Weiterlesen',
    'Wiiterläse',
    'Read more',
    'Seguir leyendo'
  ],
  'Ouverte jusqu\'au {0} · {1}': [
    'Aperta fino al {0} · {1}',
    'Offen bis {0} · {1}',
    'Offe bis {0} · {1}',
    'Open until {0} · {1}',
    'Abierta hasta el {0} · {1}'
  ],
  'Réduire': [
    'Riduci',
    'Einklappen',
    'Zueklappe',
    'Show less',
    'Mostrar menos'
  ],
  'Répondre': [
    'Rispondi',
    'Antworten',
    'Antworte',
    'Reply',
    'Responder'
  ],
  'Réponse possible {0}': [
    'Risposta possibile {0}',
    'Antwortmöglichkeit {0}',
    'Mögligi Antwort {0}',
    'Option {0}',
    'Opción {0}'
  ],
  'Titre': [
    'Titolo',
    'Titel',
    'Titel',
    'Title',
    'Título'
  ],
  'Type de publication': [
    'Tipo di pubblicazione',
    'Art des Beitrags',
    'Art vom Biitrag',
    'Kind of publication',
    'Tipo de publicación'
  ],
  'Votation close · {0}': [
    'Votazione chiusa · {0}',
    'Abstimmung beendet · {0}',
    'Abstimmig fertig · {0}',
    'Votation closed · {0}',
    'Votación cerrada · {0}'
  ],
  'Vote enregistré : il part avec la prochaine synchronisation.': [
    'Voto registrato: parte con la prossima sincronizzazione.',
    'Stimme gespeichert: Sie geht mit der nächsten Synchronisierung raus.',
    'Stimm gspeicheret: Si gaht mit de nächschte Synchronisierig use.',
    'Vote saved: it goes out with the next sync.',
    'Voto registrado: sale con la próxima sincronización.'
  ],
  'Votre article…': [
    'Il tuo articolo…',
    'Ihr Artikel…',
    'Din Artikel…',
    'Your article…',
    'Tu artículo…'
  ],
  'Votre question au groupe choisi': [
    'La tua domanda al gruppo scelto',
    'Ihre Frage an die gewählte Gruppe',
    'Dini Frog a di uusgwählt Gruppe',
    'Your question to the chosen group',
    'Tu pregunta al grupo elegido'
  ],
  'Votre réponse…': [
    'La tua risposta…',
    'Ihre Antwort…',
    'Dini Antwort…',
    'Your reply…',
    'Tu respuesta…'
  ],
  '{0} jour': [
    '{0} giorno',
    '{0} Tag',
    '{0} Tag',
    '{0} day',
    '{0} día'
  ],
  '{0} jours': [
    '{0} giorni',
    '{0} Tage',
    '{0} Täg',
    '{0} days',
    '{0} días'
  ],
  '{0} réponse': [
    '{0} risposta',
    '{0} Antwort',
    '{0} Antwort',
    '{0} reply',
    '{0} respuesta'
  ],
  '{0} réponses': [
    '{0} risposte',
    '{0} Antworten',
    '{0} Antworte',
    '{0} replies',
    '{0} respuestas'
  ],
  '{0} votant': [
    '{0} votante',
    '{0} Stimme',
    '{0} Stimm',
    '{0} voter',
    '{0} votante'
  ],
  '{0} votants': [
    '{0} votanti',
    '{0} Stimmen',
    '{0} Stimme',
    '{0} voters',
    '{0} votantes'
  ],

  // Sponsorship, trust line, hide and restrict (contacts.dart, carte_post.dart)
  'Connu·e en ligne': [
    'Conosciuto/a online',
    'Online kennengelernt',
    'Online kennegläärt',
    'Met online',
    'Conocido/a en línea'
  ],
  'Connu·e via {0}': [
    'Conosciuto/a tramite {0}',
    'Bekannt über {0}',
    'Bekannt über {0}',
    'Known via {0}',
    'Conocido/a a través de {0}'
  ],
  'Contact direct': [
    'Contatto diretto',
    'Direkter Kontakt',
    'Direkte Kontakt',
    'Direct contact',
    'Contacto directo'
  ],
  'Copier': [
    'Copia',
    'Kopieren',
    'Kopiere',
    'Copy',
    'Copiar'
  ],
  'Démasquer': [
    'Mostra di nuovo',
    'Wieder einblenden',
    'Wieder iiblände',
    'Unhide',
    'Mostrar de nuevo'
  ],
  'Faites scanner ce code par la personne parrainée (onglet Réseau, Scanner) : votre parrainage voyagera ensuite avec ses invitations.': [
    'Fai scansionare questo codice alla persona garantita (scheda Rete, Scansiona): la tua garanzia viaggerà poi con i suoi inviti.',
    'Lass diesen Code von der Person scannen, für die du bürgst (Reiter Netzwerk, Scannen): Deine Bürgschaft reist dann mit ihren Einladungen.',
    'Lah dä Code vo de Person scanne, für die du bürgsch (Reiter Netzwärch, Scanne): Dini Bürgschaft reist dänn mit ihrne Iiladige.',
    'Have the person you sponsor scan this code (Network tab, Scan): your sponsorship then travels with their invitations.',
    'Haz que la persona avalada escanee este código (pestaña Red, Escanear): tu aval viajará después con sus invitaciones.'
  ],
  'Fermer': [
    'Chiudi',
    'Schliessen',
    'Zuemache',
    'Close',
    'Cerrar'
  ],
  'Inconnu·e': [
    'Sconosciuto/a',
    'Unbekannt',
    'Unbekannt',
    'Unknown',
    'Desconocido/a'
  ],
  'Inconnu·e · via #{0}': [
    'Sconosciuto/a · tramite #{0}',
    'Unbekannt · über #{0}',
    'Unbekannt · über #{0}',
    'Unknown · via #{0}',
    'Desconocido/a · vía #{0}'
  ],
  'Mes parrains': [
    'I miei garanti',
    'Meine Bürgen',
    'Mini Bürge',
    'My sponsors',
    'Mis avalistas'
  ],
  'Ne plus restreindre': [
    'Non limitare più',
    'Nicht mehr einschränken',
    'Nüme iischränke',
    'Stop restricting',
    'Dejar de restringir'
  ],
  'Niveau {0}': [
    'Livello {0}',
    'Stufe {0}',
    'Stuefe {0}',
    'Level {0}',
    'Nivel {0}'
  ],
  'Parrainage de {0}': [
    'Garanzia per {0}',
    'Bürgschaft für {0}',
    'Bürgschaft für {0}',
    'Sponsorship of {0}',
    'Aval de {0}'
  ],
  'Parrainage refusé : {0}': [
    'Garanzia rifiutata: {0}',
    'Bürgschaft abgelehnt: {0}',
    'Bürgschaft abglehnt: {0}',
    'Sponsorship refused: {0}',
    'Aval rechazado: {0}'
  ],
  'Parrainer': [
    'Fai da garante',
    'Bürgen',
    'Bürge',
    'Sponsor',
    'Avalar'
  ],
  'Personne ne s\'est encore porté garant de vous. Demandez à un proche rencontré en vrai de vous parrainer, puis scannez son code dans l\'onglet Réseau.': [
    'Nessuno ti ha ancora fatto da garante. Chiedi a una persona cara incontrata dal vivo di farti da garante, poi scansiona il suo codice nella scheda Rete.',
    'Noch niemand bürgt für dich. Bitte eine nahestehende Person, die du wirklich getroffen hast, für dich zu bürgen, und scanne dann ihren Code im Reiter Netzwerk.',
    'No niemer bürgt für dich. Frog e Person, wo du würkli troffe häsch, öb si für dich bürgt, und scann dänn ihre Code im Reiter Netzwärch.',
    'Nobody vouches for you yet. Ask someone close you have met in person to sponsor you, then scan their code in the Network tab.',
    'Nadie te avala todavía. Pide a alguien cercano que conozcas en persona que te avale y luego escanea su código en la pestaña Red.'
  ],
  'Plus restreint·e : vos posts lui parviennent de nouveau': [
    'Non più limitato/a: i tuoi post gli arrivano di nuovo',
    'Nicht mehr eingeschränkt: Deine Beiträge erreichen die Person wieder',
    'Nüme iigschränkt: Dini Biiträg chömed wieder aa',
    'No longer restricted: your posts reach them again',
    'Ya no está restringido/a: tus publicaciones le llegan de nuevo'
  ],
  'Restreindre': [
    'Limita',
    'Einschränken',
    'Iischränke',
    'Restrict',
    'Restringir'
  ],
  'Restreint·e : ne reçoit plus rien de vous, et ce qu\'il ou elle a déjà disparaît au prochain échange': [
    'Limitato/a: non riceve più nulla da te, e ciò che ha già sparisce al prossimo scambio',
    'Eingeschränkt: Die Person erhält nichts mehr von dir, und was sie schon hat, verschwindet beim nächsten Austausch',
    'Iigschränkt: D Person überchunnt nüüt meh vo dir, und was si scho hät, verschwindet bim nächschte Uustuusch',
    'Restricted: they receive nothing from you any more, and what they already have disappears at the next exchange',
    'Restringido/a: ya no recibe nada de ti, y lo que ya tiene desaparece en el próximo intercambio'
  ],
  'Scanner un code': [
    'Scansiona un codice',
    'Code scannen',
    'Code scanne',
    'Scan a code',
    'Escanear un código'
  ],
  'Scannez l\'invitation d\'un proche, ou le code de parrainage qu\'il vous montre.': [
    'Scansiona l\'invito di una persona cara, o il codice di garanzia che ti mostra.',
    'Scanne die Einladung einer nahestehenden Person oder den Bürgschaftscode, den sie dir zeigt.',
    'Scann d Iiladig vo öpperem, wo dir nöch isch, oder de Bürgschaftscode, wo si dir zeigt.',
    'Scan a close one\'s invitation, or the sponsorship code they show you.',
    'Escanea la invitación de un allegado o el código de aval que te muestra.'
  ],
  'Ses posts s\'affichent de nouveau': [
    'I suoi post sono di nuovo visibili',
    'Die Beiträge werden wieder angezeigt',
    'D Biiträg wärdet wieder aazeigt',
    'Their posts show again',
    'Sus publicaciones vuelven a mostrarse'
  ],
  'Voisin·e · via « Autour de moi »': [
    'Vicino/a · tramite «Intorno a me»',
    'Nachbar/in · über «In meiner Nähe»',
    'Nochber/in · über «I minere Nöchi»',
    'Neighbour · via “Around me”',
    'Vecino/a · vía «Cerca de mí»'
  ],
  'Vous vous portez garant(e) de {0} : vous l\'avez rencontré(e) en vrai. Si cette personne est sanctionnée, vous perdez aussi des points.': [
    'Ti fai garante di {0}: l\'hai incontrato/a dal vivo. Se questa persona viene sanzionata, perdi anche tu dei punti.',
    'Du bürgst für {0}: Du hast die Person wirklich getroffen. Wird sie sanktioniert, verlierst auch du Punkte.',
    'Du bürgsch für {0}: Du häsch d Person würkli troffe. Wänn si sanktioniert wird, verlüürsch au du Pünkt.',
    'You vouch for {0}: you have met them in person. If they are sanctioned, you lose points too.',
    'Avalas a {0}: le conociste en persona. Si esta persona es sancionada, tú también pierdes puntos.'
  ],
  'connu·e en ligne': [
    'conosciuto/a online',
    'online kennengelernt',
    'online kennegläärt',
    'met online',
    'conocido/a en línea'
  ],
  'masqué·e': [
    'nascosto/a',
    'ausgeblendet',
    'usgblendet',
    'hidden',
    'oculto/a'
  ],
  'parrainé·e par {0}': [
    'garante: {0}',
    'Bürgen: {0}',
    'Bürge: {0}',
    'sponsored by {0}',
    'avalado por {0}'
  ],
  'pas encore parrainé·e': [
    'ancora senza garante',
    'noch ohne Bürgen',
    'no ohni Bürge',
    'no sponsor yet',
    'aún sin aval'
  ],
  'restreint·e': [
    'limitato/a',
    'eingeschränkt',
    'iigschränkt',
    'restricted',
    'restringido/a'
  ],
  '{0} se porte garant(e) de vous.': [
    '{0} si fa tuo/a garante.',
    '{0} bürgt für dich.',
    '{0} bürgt für dich.',
    '{0} vouches for you.',
    '{0} te avala.'
  ],
  '{0} · parrainé·e par {1}': [
    '{0} · garante: {1}',
    '{0} · Bürgen: {1}',
    '{0} · Bürge: {1}',
    '{0} · sponsored by {1}',
    '{0} · avalado por {1}'
  ],

  // Topics and neighbourhood (canaux.dart)
  'Aperçu : vos choix sont enregistrés, mais les sujets et « Autour de moi » ne circulent pas encore sur le vrai réseau. Pour l\'instant, seuls les posts de vos contacts vous parviennent.': [
    'Anteprima: le tue scelte sono salvate, ma gli argomenti e «Intorno a me» non circolano ancora sulla rete reale. Per ora ti arrivano solo i post dei tuoi contatti.',
    'Vorschau: Deine Auswahl wird gespeichert, aber Themen und «In meiner Nähe» laufen noch nicht über das echte Netz. Vorerst erreichen dich nur die Beiträge deiner Kontakte.',
    'Vorschau: Dini Uuswahl wird gspeicheret, aber Theme und «I minere Nöchi» laufed no nöd übers echte Netz. Vorläufig chömed nur d Biiträg vo dine Kontäkt aa.',
    'Preview: your choices are saved, but topics and “Around me” do not travel over the real network yet. For now, only your contacts\' posts reach you.',
    'Vista previa: tus elecciones se guardan, pero los temas y «Cerca de mí» aún no circulan por la red real. Por ahora solo te llegan las publicaciones de tus contactos.'
  ],
  'Aucun sujet suivi.': [
    'Nessun argomento seguito.',
    'Keine Themen gefolgt.',
    'Kei Theme gfolgt.',
    'No followed topics.',
    'Ningún tema seguido.'
  ],
  'Autour de moi': [
    'Intorno a me',
    'In meiner Nähe',
    'I minere Nöchi',
    'Around me',
    'Cerca de mí'
  ],
  'Désactivé': [
    'Disattivato',
    'Aus',
    'Uus',
    'Off',
    'Desactivado'
  ],
  'Les posts publiés sur ces sujets vous arrivent, même de gens que vous ne connaissez pas (tous parrainés).': [
    'I post pubblicati su questi argomenti ti arrivano, anche da persone che non conosci (tutte con garante).',
    'Beiträge zu diesen Themen erreichen Sie, auch von Menschen, die Sie nicht kennen (alle mit Bürgen).',
    'Biiträg zu dene Theme chömed zu dir, au vo Lüt, wo du nöd kännsch (alli mit Bürge).',
    'Posts published on these topics reach you, even from people you don\'t know (all sponsored).',
    'Te llegan las publicaciones de estos temas, incluso de personas que no conoces (todas con aval).'
  ],
  'Ne plus suivre': [
    'Non seguire più',
    'Nicht mehr folgen',
    'Nüme folge',
    'Unfollow',
    'Dejar de seguir'
  ],
  'Rayon': [
    'Raggio',
    'Umkreis',
    'Umkreis',
    'Radius',
    'Radio'
  ],
  'Recevez les posts publiés « à la ronde » par des voisins parrainés, dans le rayon choisi.': [
    'Ricevi i post pubblicati «nei dintorni» da vicini con garante, entro il raggio scelto.',
    'Erhalte Beiträge, die sponsierte Nachbarn «in der Umgebung» veröffentlichen, im gewählten Umkreis.',
    'Überchum Biiträg, wo Nochbere mit Bürge «i de Umgäbig» poschted, im gwählte Umkreis.',
    'Receive posts published “around” by sponsored neighbours, within the chosen radius.',
    'Recibe las publicaciones hechas «en los alrededores» por vecinos avalados, dentro del radio elegido.'
  ],
  'Suivre': [
    'Segui',
    'Folgen',
    'Folge',
    'Follow',
    'Seguir'
  ],
  'Sujets': [
    'Argomenti',
    'Themen',
    'Theme',
    'Topics',
    'Temas'
  ],
  'Sujets suivis': [
    'Argomenti seguiti',
    'Gefolgte Themen',
    'Gfolgti Theme',
    'Followed topics',
    'Temas seguidos'
  ],
  'Vous publiez sur : {0}': [
    'Pubblichi su: {0}',
    'Du veröffentlichst zu: {0}',
    'Du poschtisch zu: {0}',
    'You publish on: {0}',
    'Publicas en: {0}'
  ],
  'rust, jardin, vélo…': [
    'rust, giardino, bici…',
    'rust, garten, velo…',
    'rust, garte, velo…',
    'rust, garden, bike…',
    'rust, jardín, bici…'
  ],

  // Showcase and main street (vitrine.dart)
  'Aucun post en cours.': [
    'Nessun post in corso.',
    'Keine aktuellen Beiträge.',
    'Kei aktuelli Biiträg.',
    'No current posts.',
    'Ninguna publicación en curso.'
  ],
  'La rue est encore vide : aucune vitrine chez vos contacts ou voisins.': [
    'La strada è ancora vuota: nessuna vetrina tra i tuoi contatti o vicini.',
    'Die Strasse ist noch leer: Kein Schaufenster bei Ihren Kontakten oder Nachbarn.',
    'D Strass isch no leer: Kei Schuufänschter bi dine Kontakt oder Nachbere.',
    'The street is still empty: no showcase among your contacts or neighbours.',
    'La calle sigue vacía: ningún escaparate entre tus contactos o vecinos.'
  ],
  'Photographier le code': [
    'Fotografa il codice',
    'Code fotografieren',
    'Code fotografiere',
    'Take a photo of the code',
    'Fotografiar el código'
  ],
  'Choisir une capture d\'écran': [
    'Scegli uno screenshot',
    'Screenshot auswählen',
    'Screenshot uswähle',
    'Choose a screenshot',
    'Elegir una captura de pantalla'
  ],
  'Aucun code Tilo trouvé sur la photo.': [
    'Nessun codice Tilo trovato nella foto.',
    'Kein Tilo-Code auf dem Foto gefunden.',
    'Kei Tilo-Code uf em Foto gfunde.',
    'No Tilo code found in the photo.',
    'No se encontró ningún código Tilo en la foto.'
  ],
  'Votre bulletin manque dans le résultat signé par l\'auteur : il n\'a pas été compté.': [
    'La tua scheda manca nel risultato firmato dall\'autore: non è stata contata.',
    'Ihr Stimmzettel fehlt im signierten Ergebnis der Autorin oder des Autors: Er wurde nicht gezählt.',
    'Din Stimmzettel fählt im signierte Resultat vom Autor: Er isch nöd zellt worde.',
    'Your ballot is missing from the author\'s signed result: it was not counted.',
    'Tu papeleta falta en el resultado firmado por el autor: no se ha contado.'
  ],
  'Au moins {0} caractères et 3 mots': [
    'Almeno {0} caratteri e 3 parole',
    'Mindestens {0} Zeichen und 3 Wörter',
    'Mindestens {0} Zeiche und 3 Wörter',
    'At least {0} characters and 3 words',
    'Al menos {0} caracteres y 3 palabras'
  ],
  'Proposer une phrase': [
    'Proponi una frase',
    'Passphrase vorschlagen',
    'Passphrase vorschlah',
    'Suggest a passphrase',
    'Proponer una frase'
  ],
  'Notez-la sur papier : sans elle, la sauvegarde est illisible.': [
    'Annotala su carta: senza di essa il backup è illeggibile.',
    'Schreiben Sie sie auf Papier: Ohne sie ist die Sicherung unlesbar.',
    'Schriibed Sie s uf Papier: Ohni sie isch d Sicherig nöd läsbar.',
    'Write it down on paper: without it, the backup cannot be read.',
    'Anótala en papel: sin ella, la copia de seguridad es ilegible.'
  ],
  'Code de vérification': [
    'Codice di verifica',
    'Prüfcode',
    'Prüefcode',
    'Verification code',
    'Código de verificación'
  ],
  'Le terminal de votre nœud affiche-t-il exactement ce code ? Sinon, n\'appairez pas : ce code ne vient pas de votre appareil, et il recevrait votre identité.': [
    'Il terminale del tuo nodo mostra esattamente questo codice? Altrimenti non associarlo: il codice non viene dal tuo dispositivo e riceverebbe la tua identità.',
    'Zeigt das Terminal Ihres Knotens genau diesen Code? Sonst nicht koppeln: Der Code stammt nicht von Ihrem Gerät und würde Ihre Identität erhalten.',
    'Zeigt s Terminal vo dim Chnote genau dä Code? Susch nöd verbinde: De Code chunnt nöd vo dim Gerät und würd dini Identität übercho.',
    'Does your node\'s terminal show exactly this code? If not, do not pair: the code does not come from your device, and it would receive your identity.',
    '¿El terminal de tu nodo muestra exactamente este código? Si no, no lo vincules: el código no viene de tu dispositivo y recibiría tu identidad.'
  ],
  'Oui, c\'est le même': [
    'Sì, è lo stesso',
    'Ja, es ist derselbe',
    'Jo, s isch dä glich',
    'Yes, it is the same',
    'Sí, es el mismo'
  ],
  'Apparence': [
    'Aspetto',
    'Darstellung',
    'Darstellig',
    'Appearance',
    'Apariencia'
  ],
  'Comme le téléphone': [
    'Come il telefono',
    'Wie das Telefon',
    'Wie s Telefon',
    'Like the phone',
    'Como el teléfono'
  ],
  'Clair': [
    'Chiaro',
    'Hell',
    'Hell',
    'Light',
    'Claro'
  ],
  'Sombre': [
    'Scuro',
    'Dunkel',
    'Dunkel',
    'Dark',
    'Oscuro'
  ],
  'Hashtags pour {0}': [
    'Hashtag per {0}',
    'Hashtags für {0}',
    'Hashtags für {0}',
    'Hashtags for {0}',
    'Hashtags para {0}'
  ],
  'Pour retrouver ce contact plus tard (#plombier, #chorale…). Ils restent sur votre téléphone : personne ne les voit, pas même la personne.': [
    'Per ritrovare questo contatto più tardi (#idraulico, #coro…). Restano sul tuo telefono: nessuno li vede, nemmeno la persona.',
    'Um diesen Kontakt später wiederzufinden (#Sanitär, #Chor…). Sie bleiben auf Ihrem Telefon: Niemand sieht sie, auch nicht die Person selbst.',
    'Zum dä Kontakt spöter wieder finde (#Sanitär, #Chor…). Si bliibed uf dim Telefon: Niemer gseht si, au nöd d Person sälber.',
    'To find this contact again later (#plumber, #choir…). They stay on your phone: nobody sees them, not even the person.',
    'Para encontrar este contacto más tarde (#fontanero, #coro…). Se quedan en tu teléfono: nadie los ve, ni siquiera la persona.'
  ],
  'Hashtags enregistrés': [
    'Hashtag salvati',
    'Hashtags gespeichert',
    'Hashtags gspicheret',
    'Hashtags saved',
    'Hashtags guardados'
  ],
  'Trier par nom': [
    'Ordina per nome',
    'Nach Name sortieren',
    'Nach Name sortiere',
    'Sort by name',
    'Ordenar por nombre'
  ],
  'Les plus récents d\'abord': [
    'Prima i più recenti',
    'Neueste zuerst',
    'Neuschti zerscht',
    'Newest first',
    'Los más recientes primero'
  ],
  'Aucun contact dans ce filtre.': [
    'Nessun contatto in questo filtro.',
    'Keine Kontakte in diesem Filter.',
    'Kei Kontakt i dem Filter.',
    'No contact in this filter.',
    'Ningún contacto en este filtro.'
  ],
  'Tous': [
    'Tutti',
    'Alle',
    'Alli',
    'All',
    'Todos'
  ],
  'Récents ({0})': [
    'Recenti ({0})',
    'Neu ({0})',
    'Neu ({0})',
    'Recent ({0})',
    'Recientes ({0})'
  ],
  'À classer ({0})': [
    'Da classificare ({0})',
    'Einzuordnen ({0})',
    'Zum Iiordne ({0})',
    'To file ({0})',
    'Por clasificar ({0})'
  ],
  'à classer': [
    'da classificare',
    'einzuordnen',
    'zum iiordne',
    'to file',
    'por clasificar'
  ],
  'Hashtags…': [
    'Hashtag…',
    'Hashtags…',
    'Hashtags…',
    'Hashtags…',
    'Hashtags…'
  ],
  'Afficher la phrase': [
    'Mostra la frase',
    'Passphrase anzeigen',
    'Passphrase aazeige',
    'Show the passphrase',
    'Mostrar la frase'
  ],
  'Masquer la phrase': [
    'Nascondi la frase',
    'Passphrase verbergen',
    'Passphrase verstecke',
    'Hide the passphrase',
    'Ocultar la frase'
  ],
  'Tilo {0} est disponible.': [
    'Tilo {0} è disponibile.',
    'Tilo {0} ist verfügbar.',
    'Tilo {0} isch verfüegbar.',
    'Tilo {0} is available.',
    'Tilo {0} está disponible.'
  ],
  'Mettre à jour': [
    'Aggiorna',
    'Aktualisieren',
    'Aktualisiere',
    'Update',
    'Actualizar'
  ],
  'Plus tard': [
    'Più tardi',
    'Später',
    'Spöter',
    'Later',
    'Más tarde'
  ],
  'Vous avez la dernière version (ou GitHub ne répond pas).': [
    'Hai l\'ultima versione (oppure GitHub non risponde).',
    'Sie haben die neueste Version (oder GitHub antwortet nicht).',
    'Du hesch di neuschti Version (oder GitHub git kei Antwort).',
    'You have the latest version (or GitHub does not answer).',
    'Tienes la última versión (o GitHub no responde).'
  ],
  'Le fichier se télécharge dans le navigateur : ouvrez-le pour installer la mise à jour. Vos données sont gardées.': [
    'Il file si scarica nel browser: aprilo per installare l\'aggiornamento. I tuoi dati vengono conservati.',
    'Die Datei wird im Browser heruntergeladen: Öffnen Sie sie, um das Update zu installieren. Ihre Daten bleiben erhalten.',
    'D Datei wird im Browser abeglade: Mach si uf zum s Update installiere. Dini Date bliibed erhalte.',
    'The file downloads in the browser: open it to install the update. Your data is kept.',
    'El archivo se descarga en el navegador: ábrelo para instalar la actualización. Tus datos se conservan.'
  ],
  'Mise à jour de l\'appli': [
    'Aggiornamento dell\'app',
    'App-Aktualisierung',
    'App-Aktualisierig',
    'App update',
    'Actualización de la app'
  ],
  'Version installée : {0}': [
    'Versione installata: {0}',
    'Installierte Version: {0}',
    'Installierti Version: {0}',
    'Installed version: {0}',
    'Versión instalada: {0}'
  ],
  'Vérifier': [
    'Verifica',
    'Prüfen',
    'Prüefe',
    'Check',
    'Comprobar'
  ],
  'Vérifier automatiquement (une fois par jour)': [
    'Verifica automaticamente (una volta al giorno)',
    'Automatisch prüfen (einmal pro Tag)',
    'Automatisch prüefe (eimal am Tag)',
    'Check automatically (once a day)',
    'Comprobar automáticamente (una vez al día)'
  ],
  'Demande seulement à GitHub quelle est la dernière version.': [
    'Chiede solo a GitHub qual è l\'ultima versione.',
    'Fragt GitHub nur nach der neuesten Version.',
    'Fröget GitHub nume, was di neuschti Version isch.',
    'Only asks GitHub which version is the latest.',
    'Solo pregunta a GitHub cuál es la última versión.'
  ],
  'Revoir la présentation': [
    'Rivedi la presentazione',
    'Einführung erneut ansehen',
    'D Iifüehrig nomol aaluege',
    'See the introduction again',
    'Ver de nuevo la presentación'
  ],
  'Passer': [
    'Salta',
    'Überspringen',
    'Überspringe',
    'Skip',
    'Saltar'
  ],
  'Suivant': [
    'Avanti',
    'Weiter',
    'Wiiter',
    'Next',
    'Siguiente'
  ],
  'Commencer': [
    'Inizia',
    'Loslegen',
    'Los gaht\'s',
    'Get started',
    'Empezar'
  ],
  'Bienvenue sur Tilo': [
    'Benvenuto su Tilo',
    'Willkommen bei Tilo',
    'Willkomme bi Tilo',
    'Welcome to Tilo',
    'Bienvenido a Tilo'
  ],
  'Le réseau social des gens que vous croisez vraiment : votre famille, vos voisins, les commerçants du coin.': [
    'Il social network delle persone che incontri davvero: la tua famiglia, i tuoi vicini, i negozi del quartiere.',
    'Das soziale Netzwerk der Menschen, denen Sie wirklich begegnen: Ihre Familie, Ihre Nachbarn, die Läden um die Ecke.',
    'S soziale Netzwärk vo de Lüt, wo du würkli triffsch: dini Familie, dini Nachbere, d Läde im Quartier.',
    'The social network of the people you really meet: your family, your neighbours, the local shops.',
    'La red social de la gente con la que te cruzas de verdad: tu familia, tus vecinos, las tiendas del barrio.'
  ],
  'Vos données restent chez vous': [
    'I tuoi dati restano a casa tua',
    'Ihre Daten bleiben bei Ihnen',
    'Dini Date bliibed bi dir',
    'Your data stays with you',
    'Tus datos se quedan contigo'
  ],
  'Pas de serveur central, pas de publicité, pas d\'algorithme. Ce que vous publiez reste sur votre téléphone et sur celui des personnes que vous choisissez.': [
    'Nessun server centrale, nessuna pubblicità, nessun algoritmo. Ciò che pubblichi resta sul tuo telefono e su quello delle persone che scegli.',
    'Kein zentraler Server, keine Werbung, kein Algorithmus. Was Sie veröffentlichen, bleibt auf Ihrem Telefon und auf dem der Menschen, die Sie wählen.',
    'Kei zentrale Server, kei Wärbig, kein Algorithmus. Was du poschtisch, bliibt uf dim Telefon und uf dem vo de Lüt, wo du uswählsch.',
    'No central server, no ads, no algorithm. What you post stays on your phone and on the phones of the people you choose.',
    'Sin servidor central, sin publicidad, sin algoritmo. Lo que publicas se queda en tu teléfono y en el de las personas que eliges.'
  ],
  'On s\'ajoute en vrai': [
    'Ci si aggiunge di persona',
    'Man fügt sich persönlich hinzu',
    'Mer füeget sich persönlich dezue',
    'You add each other in person',
    'Nos añadimos en persona'
  ],
  'Pour ajouter quelqu\'un, retrouvez-vous : l\'un montre son code, l\'autre le scanne, et vous vérifiez que les mêmes 4 chiffres s\'affichent.': [
    'Per aggiungere qualcuno, incontratevi: uno mostra il suo codice, l\'altro lo scansiona e verificate che compaiano le stesse 4 cifre.',
    'Um jemanden hinzuzufügen, treffen Sie sich: Eine Person zeigt ihren Code, die andere scannt ihn, und Sie prüfen, dass dieselben 4 Ziffern erscheinen.',
    'Zum öpper dezuefüege, trefft eu: Eis zeigt sin Code, s ander scannt ne, und ihr lueged, dass di glichen 4 Ziffere erschiined.',
    'To add someone, meet up: one shows their code, the other scans it, and you check the same 4 digits appear.',
    'Para añadir a alguien, quedad: uno muestra su código, el otro lo escanea y comprobáis que aparecen las mismas 4 cifras.'
  ],
  'Léger et éphémère': [
    'Leggero ed effimero',
    'Leicht und vergänglich',
    'Liecht und vergänglich',
    'Light and short-lived',
    'Ligero y efímero'
  ],
  'Vos posts s\'effacent après 7 jours, sauf ceux que vous gardez en vitrine. Vous choisissez qui les voit : famille, voisins, pro…': [
    'I tuoi post si cancellano dopo 7 giorni, tranne quelli che tieni in vetrina. Scegli tu chi li vede: famiglia, vicini, lavoro…',
    'Ihre Beiträge verschwinden nach 7 Tagen, ausser denen im Schaufenster. Sie wählen, wer sie sieht: Familie, Nachbarn, Beruf…',
    'Dini Poscht verschwinded nach 7 Täg, usser die im Schaufänschter. Du wählsch, wer si gseht: Familie, Nachbere, Pro…',
    'Your posts fade after 7 days, except those you keep in your showcase. You choose who sees them: family, neighbours, work…',
    'Tus publicaciones se borran tras 7 días, salvo las que guardas en el escaparate. Tú eliges quién las ve: familia, vecinos, trabajo…'
  ],
  'Les points Tilo': [
    'I punti Tilo',
    'Die Tilo-Punkte',
    'D Tilo-Pünkt',
    'Tilo points',
    'Los puntos Tilo'
  ],
  'Un QR code sur une affiche, un objet à vendre, un chat perdu : scannez-le pour voir et répondre, sans échanger vos numéros.': [
    'Un QR code su un manifesto, un oggetto in vendita, un gatto smarrito: scansionalo per vedere e rispondere, senza scambiarvi i numeri.',
    'Ein QR-Code auf einem Plakat, einem Verkaufsgegenstand, bei einer vermissten Katze: Scannen Sie ihn, um zu sehen und zu antworten, ohne Nummern auszutauschen.',
    'En QR-Code uf emene Plakat, emene Gegestand zum Verchaufe, bi ere verlorene Chatz: Scann ne zum luege und antworte, ohni Nummere uszuusche.',
    'A QR code on a poster, an item for sale, a lost cat: scan it to look and answer, without exchanging phone numbers.',
    'Un código QR en un cartel, un objeto en venta, un gato perdido: escanéalo para ver y responder, sin intercambiar números.'
  ],
  'Une précaution': [
    'Una precauzione',
    'Eine Vorsichtsmassnahme',
    'E Vorsichtsmassnahm',
    'One precaution',
    'Una precaución'
  ],
  'Faites une sauvegarde (Moi → Sauvegarde) et notez votre phrase secrète sur papier : c\'est la seule façon de retrouver votre compte si vous perdez votre téléphone.': [
    'Fai un backup (Io → Backup) e annota la tua frase segreta su carta: è l\'unico modo per ritrovare il tuo account se perdi il telefono.',
    'Machen Sie eine Sicherung (Ich → Sicherung) und notieren Sie Ihre geheime Passphrase auf Papier: Nur so finden Sie Ihr Konto wieder, wenn Sie Ihr Telefon verlieren.',
    'Mach e Sicherig (Ich → Sicherig) und schriib dini gheimi Passphrase uf Papier: Nume so findsch dis Konto wieder, wenn du dis Telefon verlüürsch.',
    'Make a backup (Me → Backup) and write your secret passphrase down on paper: it is the only way to get your account back if you lose your phone.',
    'Haz una copia de seguridad (Yo → Copia) y anota tu frase secreta en papel: es la única forma de recuperar tu cuenta si pierdes el teléfono.'
  ],
  'Glissez pour remonter la rue.': [
    'Scorri per risalire la via.',
    'Wischen Sie, um die Gasse entlangzugehen.',
    'Wüsch zum d Gass ufelaufe.',
    'Swipe to walk up the street.',
    'Desliza para recorrer la calle.'
  ],
  'Les vitrines de vos contacts et, si vous suivez « Autour de moi », des voisins. Touchez un nom pour entrer.': [
    'Le vetrine dei tuoi contatti e, se segui « Intorno a me », dei vicini. Tocca un nome per entrare.',
    'Die Schaufenster Ihrer Kontakte und, wenn Sie «In meiner Nähe» folgen, der Nachbarn. Tippen Sie auf einen Namen, um einzutreten.',
    'D Schufänschter vo dine Kontäkt und, wenn du «I minere Nöchi» folgsch, vo de Nachbare. Tipp uf en Name, zum ie ga.',
    'The showcases of your contacts and, if you follow “Around me”, of neighbours. Tap a name to go in.',
    'Los escaparates de tus contactos y, si sigues «Cerca de mí», de los vecinos. Toca un nombre para entrar.'
  ],
  'Ma vitrine': [
    'La mia vetrina',
    'Mein Schaufenster',
    'Mis Schaufänschter',
    'My showcase',
    'Mi escaparate'
  ],
  'Posts du moment': [
    'Post del momento',
    'Aktuelle Beiträge',
    'Aktuelli Biiträg',
    'Current posts',
    'Publicaciones del momento'
  ],
  'Rien en vitrine pour l\'instant.': [
    'Niente in vetrina per ora.',
    'Im Moment nichts im Schaufenster.',
    'Im Momänt nüt im Schufänschter.',
    'Nothing in the showcase for now.',
    'Nada en el escaparate por ahora.'
  ],
  'Rue': [
    'Strada',
    'Strasse',
    'Strooss',
    'Street',
    'Calle'
  ],
  'Voir sa vitrine': [
    'Vedi la sua vetrina',
    'Schaufenster ansehen',
    'Schaufänschter aaluege',
    'See their showcase',
    'Ver su escaparate'
  ],
  'Vos posts gardés en avant, et vos posts du moment.': [
    'I tuoi post in evidenza e i tuoi post del momento.',
    'Deine hervorgehobenen Beiträge und deine aktuellen Beiträge.',
    'Dini hervorghobne Biiträg und dini aktuelle Biiträg.',
    'Your posts kept up front, and your current posts.',
    'Tus publicaciones destacadas y tus publicaciones del momento.'
  ],
  'Votre vitrine est vide : touchez « Vitrine » sous un de vos posts pour le garder en avant.': [
    'La tua vetrina è vuota: tocca «Vetrina» sotto uno dei tuoi post per tenerlo in evidenza.',
    'Dein Schaufenster ist leer: Tippe unter einem deiner Beiträge auf «Schaufenster», um ihn hervorzuheben.',
    'Dis Schaufänschter isch leer: Tipp under eim vo dine Biiträg uf «Schaufänschter», zum en vorne z bhalte.',
    'Your showcase is empty: tap “Showcase” under one of your posts to keep it up front.',
    'Tu escaparate está vacío: toca «Escaparate» bajo una de tus publicaciones para destacarla.'
  ],
  'contact': [
    'contatto',
    'Kontakt',
    'Kontakt',
    'contact',
    'contacto'
  ],
  'voisin·e': [
    'vicino/a',
    'Nachbar·in',
    'Nachbar·in',
    'neighbour',
    'vecino/a'
  ],
  '{0} en vitrine': [
    '{0} in vetrina',
    '{0} im Schaufenster',
    '{0} im Schaufänschter',
    '{0} in the showcase',
    '{0} en el escaparate'
  ],
  'Écrire': [
    'Scrivi',
    'Schreiben',
    'Schriibe',
    'Write',
    'Escribir'
  ],

  // Backup and linked computers (sauvegarde.dart, creation_compte.dart)
  'Au moins {0} caractères': [
    'Almeno {0} caratteri',
    'Mindestens {0} Zeichen',
    'Mindeschtens {0} Zeiche',
    'At least {0} characters',
    'Al menos {0} caracteres'
  ],
  'Aucun ordinateur lié.': [
    'Nessun computer collegato.',
    'Kein verknüpfter Computer.',
    'Kei verknüpfte Computer.',
    'No linked computer.',
    'Ningún ordenador vinculado.'
  ],
  'Aucune sauvegarde. Sans elle (ni nœud perso), perdre son téléphone fait perdre ses contacts.': [
    'Nessun backup. Senza (e senza nodo personale), perdere il telefono significa perdere i contatti.',
    'Keine Sicherung. Ohne sie (und ohne eigenen Knoten) gehen mit dem Telefon auch die Kontakte verloren.',
    'Kei Sicherig. Ohni si (und ohni persönlichi Chnote) gönd mit em Telefon au d Kontäkt verlore.',
    'No backup. Without one (or a personal node), losing your phone means losing your contacts.',
    'Sin copia de seguridad. Sin ella (ni nodo personal), perder el teléfono significa perder los contactos.'
  ],
  'Chaque liaison expire après 30 jours ; déliez un ordinateur que vous n\'utilisez plus.': [
    'Ogni collegamento scade dopo 30 giorni; scollega un computer che non usi più.',
    'Jede Verknüpfung läuft nach 30 Tagen ab; trenne einen Computer, den du nicht mehr nutzt.',
    'Jedi Verknüpfig lauft nach 30 Täg ab; trenn en Computer, wo du nüme bruuchsch.',
    'Each link expires after 30 days; unlink a computer you no longer use.',
    'Cada vínculo caduca a los 30 días; desvincula un ordenador que ya no uses.'
  ],
  'Continuer': [
    'Continua',
    'Weiter',
    'Wiiter',
    'Continue',
    'Continuar'
  ],
  'Copier le chemin du fichier': [
    'Copia il percorso del file',
    'Dateipfad kopieren',
    'Dateipfad kopiere',
    'Copy the file path',
    'Copiar la ruta del archivo'
  ],
  'Copiez d\'abord le fichier de sauvegarde sur ce téléphone, puis indiquez son chemin.': [
    'Copia prima il file di backup su questo telefono, poi indica il suo percorso.',
    'Kopiere zuerst die Sicherungsdatei auf dieses Telefon und gib dann ihren Pfad an.',
    'Kopier zerscht d Sicherigsdatei uf das Telefon und gib dänn ihre Pfad aa.',
    'First copy the backup file to this phone, then give its path.',
    'Copia primero el archivo de copia de seguridad en este teléfono y luego indica su ruta.'
  ],
  'Dernière sauvegarde : {0}. Identité, contacts, vitrine et messages, chiffrés par votre phrase. Vous en êtes responsable.': [
    'Ultimo backup: {0}. Identità, contatti, vetrina e messaggi, cifrati con la tua frase. Ne sei responsabile.',
    'Letzte Sicherung: {0}. Identität, Kontakte, Schaufenster und Nachrichten, verschlüsselt mit Ihrer Passphrase. Sie sind dafür verantwortlich.',
    'Letschti Sicherig: {0}. Identität, Kontäkt, Schaufänschter und Nachrichte, verschlüsslet mit dinere Passphrase. Du bisch dafür verantwortlich.',
    'Last backup: {0}. Identity, contacts, showcase and messages, encrypted with your passphrase. You are responsible for it.',
    'Última copia: {0}. Identidad, contactos, escaparate y mensajes, cifrados con tu frase. Eres responsable de ella.'
  ],
  'Délier': [
    'Scollega',
    'Trennen',
    'Trenne',
    'Unlink',
    'Desvincular'
  ],
  'Délier cet ordinateur ?': [
    'Scollegare questo computer?',
    'Diesen Computer trennen?',
    'Dä Computer trenne?',
    'Unlink this computer?',
    '¿Desvincular este ordenador?'
  ],
  'Encore une fois': [
    'Ancora una volta',
    'Noch einmal',
    'Nomal',
    'Once more',
    'Otra vez'
  ],
  'Fichier': [
    'File',
    'Datei',
    'Datei',
    'File',
    'Archivo'
  ],
  'Fichier : {0}. Copiez-le en lieu sûr (ordinateur, clé USB) : il permet de tout restaurer sur un nouveau téléphone.': [
    'File: {0}. Copialo in un posto sicuro (computer, chiavetta USB): permette di ripristinare tutto su un nuovo telefono.',
    'Datei: {0}. Kopiere sie an einen sicheren Ort (Computer, USB-Stick): Damit lässt sich alles auf einem neuen Telefon wiederherstellen.',
    'Datei: {0}. Kopier si an en sichere Ort (Computer, USB-Stick): Dämit chasch alles uf emne neue Telefon widerherstelle.',
    'File: {0}. Copy it somewhere safe (computer, USB stick): it restores everything on a new phone.',
    'Archivo: {0}. Cópialo en un lugar seguro (ordenador, memoria USB): permite restaurarlo todo en un teléfono nuevo.'
  ],
  'J\'ai perdu mon téléphone : restaurer une sauvegarde': [
    'Ho perso il telefono: ripristina un backup',
    'Ich habe mein Telefon verloren: Sicherung wiederherstellen',
    'Ich ha mis Telefon verlore: Sicherig widerherstelle',
    'I lost my phone: restore a backup',
    'He perdido mi teléfono: restaurar una copia'
  ],
  'Les deux phrases diffèrent.': [
    'Le due frasi sono diverse.',
    'Die beiden Passphrasen sind verschieden.',
    'Di beide Passphrase sind verschiede.',
    'The two passphrases differ.',
    'Las dos frases son distintas.'
  ],
  'Ordinateurs liés': [
    'Computer collegati',
    'Verknüpfte Computer',
    'Verknüpfti Computer',
    'Linked computers',
    'Ordenadores vinculados'
  ],
  'Phrase secrète': [
    'Frase segreta',
    'Geheime Passphrase',
    'Gheimi Passphrase',
    'Secret passphrase',
    'Frase secreta'
  ],
  'Restaurer une sauvegarde': [
    'Ripristina un backup',
    'Sicherung wiederherstellen',
    'Sicherig widerherstelle',
    'Restore a backup',
    'Restaurar una copia'
  ],
  'Sauvegarde': [
    'Backup',
    'Sicherung',
    'Sicherig',
    'Backup',
    'Copia de seguridad'
  ],
  'Sauvegarde chiffrée écrite ({0} Ko).': [
    'Backup cifrato scritto ({0} KB).',
    'Verschlüsselte Sicherung geschrieben ({0} KB).',
    'Verschlüssleti Sicherig gschribe ({0} KB).',
    'Encrypted backup written ({0} KB).',
    'Copia cifrada guardada ({0} KB).'
  ],
  'Sauvegarder': [
    'Salva backup',
    'Sichern',
    'Sichere',
    'Back up',
    'Guardar copia'
  ],
  'Valider': [
    'Conferma',
    'Bestätigen',
    'Bestätige',
    'Confirm',
    'Confirmar'
  ],
  'accès complet': [
    'accesso completo',
    'Vollzugriff',
    'Volle Zuegriff',
    'full access',
    'acceso completo'
  ],
  'expire le {0}': [
    'scade il {0}',
    'läuft ab am {0}',
    'lauft ab am {0}',
    'expires on {0}',
    'caduca el {0}'
  ],
  'lecture seule': [
    'sola lettura',
    'nur Lesen',
    'nur Läse',
    'read-only',
    'solo lectura'
  ],
  '« {0} » ne pourra plus rien lire ni faire en votre nom.': [
    '«{0}» non potrà più leggere né fare nulla a tuo nome.',
    '«{0}» kann dann nichts mehr in deinem Namen lesen oder tun.',
    '«{0}» cha dänn nüt meh i dim Name läse oder mache.',
    '“{0}” will no longer be able to read or do anything on your behalf.',
    '«{0}» ya no podrá leer ni hacer nada en tu nombre.'
  ],

  // Proof of meeting (rencontre.dart, contacts.dart, carte_post.dart)
  'Contact direct · rencontre à confirmer': [
    'Contatto diretto · incontro da confermare',
    'Direkter Kontakt · Treffen zu bestätigen',
    'Direkte Kontakt · Träffe no z bestätige',
    'Direct contact · meeting to confirm',
    'Contacto directo · encuentro por confirmar'
  ],
  'Rencontrer {0} ?': [
    'Incontrare {0}?',
    '{0} treffen?',
    '{0} träffe?',
    'Meet {0}?',
    '¿Conocer a {0}?'
  ],
  'Comparez ces 4 chiffres avec ceux de l\'autre écran :': [
    'Confronta queste 4 cifre con quelle dell\'altro schermo:',
    'Vergleichen Sie diese 4 Ziffern mit denen auf dem anderen Bildschirm:',
    'Vergliich die 4 Ziffere mit dene uf em andere Bildschirm:',
    'Compare these 4 digits with those on the other screen:',
    'Compara estas 4 cifras con las de la otra pantalla:'
  ],
  'Ils diffèrent': [
    'Sono diverse',
    'Sie sind verschieden',
    'Si sind andersch',
    'They differ',
    'Son distintas'
  ],
  'Ils sont identiques': [
    'Sono uguali',
    'Sie sind gleich',
    'Si sind gliich',
    'They match',
    'Son iguales'
  ],
  'Zone {0} · empreinte {1}': [
    'Zona {0} · impronta {1}',
    'Zone {0} · Fingerabdruck {1}',
    'Zone {0} · Fingerabdruck {1}',
    'Zone {0} · fingerprint {1}',
    'Zona {0} · huella {1}'
  ],
  'Déjà rencontré·e : cela confirme de nouveau votre rencontre.': [
    'Già incontrato/a: questo conferma di nuovo il vostro incontro.',
    'Bereits getroffen: Das bestätigt Ihr Treffen erneut.',
    'Scho troffe: Das bestätigt öies Träffe nomal.',
    'Already met: this confirms your meeting again.',
    'Ya os conocéis: esto confirma de nuevo vuestro encuentro.'
  ],
  'Déjà dans vos contacts : cela confirme votre rencontre.': [
    'Già nei tuoi contatti: questo conferma il vostro incontro.',
    'Bereits in Ihren Kontakten: Das bestätigt Ihr Treffen.',
    'Scho i dine Kontäkt: Das bestätigt öies Träffe.',
    'Already in your contacts: this confirms your meeting.',
    'Ya está en tus contactos: esto confirma vuestro encuentro.'
  ],
  'Parrainé·e par vos contacts : {0}': [
    'Garantito/a dai tuoi contatti: {0}',
    'Verbürgt von Ihren Kontakten: {0}',
    'Verbürgt vo dine Kontäkt: {0}',
    'Sponsored by your contacts: {0}',
    'Avalado/a por tus contactos: {0}'
  ],
  'Connu·e depuis le {0}': [
    'Conosciuto/a dal {0}',
    'Bekannt seit dem {0}',
    'Bekannt sit em {0}',
    'Known since {0}',
    'Conocido/a desde el {0}'
  ],
  'Nouveau pour vous : personne que vous connaissez n\'a rencontré ce compte.': [
    'Nuovo per te: nessuno che conosci ha incontrato questo account.',
    'Neu für Sie: Niemand, den Sie kennen, hat dieses Konto getroffen.',
    'Neu für dich: Niemer, wo du kennsch, het das Konto troffe.',
    'New to you: nobody you know has met this account.',
    'Nuevo para ti: nadie que conozcas ha conocido esta cuenta.'
  ],
  'Vous avez rencontré {0} ✓': [
    'Hai incontrato {0} ✓',
    'Sie haben {0} getroffen ✓',
    'Du hesch {0} troffe ✓',
    'You met {0} ✓',
    'Has conocido a {0} ✓'
  ],
  'La rencontre est signée par vous deux.': [
    'L\'incontro è firmato da entrambi.',
    'Das Treffen ist von Ihnen beiden unterschrieben.',
    'S Träffe isch vo öich beidne unterschribe.',
    'The meeting is signed by both of you.',
    'El encuentro está firmado por los dos.'
  ],
  'Ranger dans un groupe :': [
    'Metti in un gruppo:',
    'In eine Gruppe einordnen:',
    'Inere Gruppe zueordne:',
    'File in a group:',
    'Clasificar en un grupo:'
  ],
  'Code refusé : {0}': [
    'Codice rifiutato: {0}',
    'Code abgelehnt: {0}',
    'Code abglehnt: {0}',
    'Code refused: {0}',
    'Código rechazado: {0}'
  ],
  'En attente de la confirmation de {0}…': [
    'In attesa della conferma di {0}…',
    'Warten auf die Bestätigung von {0}…',
    'Warte uf d Bestätigung vo {0}…',
    'Waiting for {0} to confirm…',
    'Esperando la confirmación de {0}…'
  ],
  'Pas de réseau ? Montrez votre code': [
    'Nessuna rete? Mostra il tuo codice',
    'Kein Netz? Zeigen Sie Ihren Code',
    'Kei Netz? Zeig din Code',
    'No network? Show your code',
    '¿Sin red? Muestra tu código'
  ],
  '{0} scanne ce code avec « Scanner ». La rencontre sera complète à votre prochaine synchronisation avec {0}.': [
    '{0} scansiona questo codice con «Scansiona». L\'incontro sarà completo alla vostra prossima sincronizzazione.',
    '{0} scannt diesen Code mit «Scannen». Das Treffen ist bei Ihrer nächsten Synchronisierung mit {0} vollständig.',
    '{0} scannt dä Code mit «Scanne». S Träffe isch bi dinere nächschte Synchronisierig mit {0} komplett.',
    '{0} scans this code with “Scan”. The meeting is complete at your next sync with {0}.',
    '{0} escanea este código con «Escanear». El encuentro estará completo en tu próxima sincronización con {0}.'
  ],
  'Scanner son code': [
    'Scansiona il suo codice',
    'Den Code scannen',
    'Dä Code scanne',
    'Scan their code',
    'Escanear su código'
  ],
  'Signature de la rencontre avec {0}…': [
    'Firma dell\'incontro con {0}…',
    'Treffen mit {0} wird unterschrieben…',
    'S Träffe mit {0} wird unterschribe…',
    'Signing the meeting with {0}…',
    'Firmando el encuentro con {0}…'
  ],
  'Pas de réponse : demandez-lui de montrer son code de rencontre, et scannez-le.': [
    'Nessuna risposta: chiedigli di mostrare il suo codice d\'incontro e scansionalo.',
    'Keine Antwort: Bitten Sie die Person, ihren Treffen-Code zu zeigen, und scannen Sie ihn.',
    'Kei Antwort: Frog d Person, ihre Träffe-Code z zeige, und scann en.',
    'No answer: ask them to show their meeting code, and scan it.',
    'Sin respuesta: pídele que muestre su código de encuentro y escanéalo.'
  ],
  'Rencontrer quelqu\'un': [
    'Incontrare qualcuno',
    'Jemanden treffen',
    'Öpper träffe',
    'Meet someone',
    'Conocer a alguien'
  ],
  'Faites scanner ce code par la personne en face de vous. Il ne vaut que 10 minutes et ne sert qu\'en face à face : ne l\'envoyez pas.': [
    'Fai scansionare questo codice dalla persona davanti a te. Vale solo 10 minuti e serve solo faccia a faccia: non inviarlo.',
    'Lassen Sie diesen Code von der Person vor Ihnen scannen. Er gilt nur 10 Minuten und nur von Angesicht zu Angesicht: Schicken Sie ihn nicht.',
    'Lah dä Code vo de Person vor dir scanne. Er gilt nume 10 Minute und nume vo Aagsicht zu Aagsicht: schick en nöd.',
    'Let the person in front of you scan this code. It is valid for 10 minutes only and only face to face: do not send it.',
    'Haz que la persona que tienes delante escanee este código. Solo vale 10 minutos y solo cara a cara: no lo envíes.'
  ],
  'Code expiré': [
    'Codice scaduto',
    'Code abgelaufen',
    'Code abgloffe',
    'Code expired',
    'Código caducado'
  ],
  'Nouveau code': [
    'Nuovo codice',
    'Neuer Code',
    'Neue Code',
    'New code',
    'Nuevo código'
  ],
  'Encore {0}:{1}': [
    'Ancora {0}:{1}',
    'Noch {0}:{1}',
    'No {0}:{1}',
    '{0}:{1} left',
    'Quedan {0}:{1}'
  ],
  'Pas de réseau ? Scanner son code': [
    'Nessuna rete? Scansiona il suo codice',
    'Kein Netz? Den Code der Person scannen',
    'Kei Netz? Dä Code vo de Person scanne',
    'No network? Scan their code',
    '¿Sin red? Escanea su código'
  ],
  'Invitation en ligne': [
    'Invito online',
    'Online-Einladung',
    'Online-Iiladig',
    'Online invitation',
    'Invitación en línea'
  ],
  'Valable 30 jours, elle peut être envoyée par message. Elle crée un contact « en ligne » : pour être « rencontrés », il faudra vous voir en vrai.': [
    'Valido 30 giorni, può essere inviato per messaggio. Crea un contatto «online»: per essere «incontrati» dovrete vedervi di persona.',
    '30 Tage gültig, kann per Nachricht verschickt werden. Sie erstellt einen «Online»-Kontakt: Um «getroffen» zu sein, müssen Sie sich persönlich sehen.',
    '30 Täg gültig, chan per Nachricht gschickt werde. Si macht en «Online»-Kontakt: Zum «troffe» si, mönd er öich persönlich gseh.',
    'Valid 30 days, it may be sent by message. It creates an “online” contact: to be “met”, you will have to see each other in person.',
    'Válida 30 días, puede enviarse por mensaje. Crea un contacto «en línea»: para estar «conocidos», tendréis que veros en persona.'
  ],
  'Ajouter un contact en ligne ?': [
    'Aggiungere un contatto online?',
    'Online-Kontakt hinzufügen?',
    'Online-Kontakt hinzuefüege?',
    'Add an online contact?',
    '¿Añadir un contacto en línea?'
  ],
  'Contact « en ligne » : rencontrez-vous en vrai pour le confirmer.': [
    'Contatto «online»: incontratevi di persona per confermarlo.',
    '«Online»-Kontakt: Treffen Sie sich persönlich, um ihn zu bestätigen.',
    '«Online»-Kontakt: Träffed öich persönlich zum en bestätige.',
    '“Online” contact: meet in person to confirm it.',
    'Contacto «en línea»: veros en persona para confirmarlo.'
  ],
  'En face à face : l\'un montre son code, l\'autre le scanne, puis vous comparez 4 chiffres. La rencontre est signée par vous deux.': [
    'Faccia a faccia: uno mostra il suo codice, l\'altro lo scansiona, poi confrontate 4 cifre. L\'incontro è firmato da entrambi.',
    'Von Angesicht zu Angesicht: Eine Person zeigt ihren Code, die andere scannt ihn, dann vergleichen Sie 4 Ziffern. Das Treffen ist von Ihnen beiden unterschrieben.',
    'Vo Aagsicht zu Aagsicht: Eis zeigt sin Code, s andere scannt en, dänn vergliiched er 4 Ziffere. S Träffe isch vo öich beidne unterschribe.',
    'Face to face: one shows a code, the other scans it, then you compare 4 digits. The meeting is signed by both of you.',
    'Cara a cara: uno muestra su código, el otro lo escanea y comparáis 4 cifras. El encuentro queda firmado por los dos.'
  ],
  'Montrer mon code': [
    'Mostra il mio codice',
    'Meinen Code zeigen',
    'Min Code zeige',
    'Show my code',
    'Mostrar mi código'
  ],
  'Scannez le code de rencontre d\'une personne en face de vous, ou le code de parrainage qu\'elle vous montre.': [
    'Scansiona il codice d\'incontro di una persona davanti a te, o il codice di garanzia che ti mostra.',
    'Scannen Sie den Treffen-Code einer Person vor Ihnen oder den Bürgschaftscode, den sie Ihnen zeigt.',
    'Scann de Träffe-Code vonere Person vor dir oder de Bürgschaftscode, wo si dir zeigt.',
    'Scan the meeting code of a person in front of you, or the sponsorship code they show you.',
    'Escanea el código de encuentro de una persona que tengas delante, o el código de aval que te muestre.'
  ],
  'rencontré·e le {0}': [
    'incontrato/a il {0}',
    'getroffen am {0}',
    'troffe am {0}',
    'met on {0}',
    'conocido/a el {0}'
  ],
  'rencontre en attente de sa signature': [
    'incontro in attesa della sua firma',
    'Treffen wartet auf die Unterschrift',
    'Träffe wartet uf d Unterschrift',
    'meeting waiting for their signature',
    'encuentro pendiente de su firma'
  ],
  'rencontré·e avant 0.7 : à confirmer': [
    'incontrato/a prima della 0.7: da confermare',
    'vor 0.7 getroffen: zu bestätigen',
    'vor 0.7 troffe: no z bestätige',
    'met before 0.7: to confirm',
    'conocido/a antes de la 0.7: por confirmar'
  ],
  'contact en ligne : rencontrez-vous pour confirmer': [
    'contatto online: incontratevi per confermare',
    'Online-Kontakt: Treffen Sie sich zur Bestätigung',
    'Online-Kontakt: Träffed öich zum Bestätige',
    'online contact: meet to confirm',
    'contacto en línea: veros para confirmar'
  ],
  'Confirmer notre rencontre': [
    'Conferma il nostro incontro',
    'Unser Treffen bestätigen',
    'Öies Träffe bestätige',
    'Confirm our meeting',
    'Confirmar nuestro encuentro'
  ],
  // Random jury (P1-1) and observed tier (P0-5)
  'Un jury demande une modification : invisible pour les autres': [
    'Una giuria chiede una modifica: invisibile per gli altri',
    'Eine Jury verlangt eine Änderung: für andere unsichtbar',
    'E Jury verlangt e Änderig: für anderi unsichtbar',
    'A jury asks for an edit: invisible to others',
    'Un jurado pide una modificación: invisible para los demás'
  ],
  'Pas accepté par {0} contact(s) : votre palier ou votre quota, vu de chez eux, ne le permet pas encore': [
    'Non accettato da {0} contatto/i: il tuo livello o la tua quota, visti da loro, non lo permettono ancora',
    'Von {0} Kontakt(en) nicht angenommen: Ihre Stufe oder Ihr Kontingent erlaubt es aus deren Sicht noch nicht',
    'Vo {0} Kontakt(e) nöd aagnoh: dini Stuefe oder dis Kontingent erlaubt das us ihrer Sicht no nöd',
    'Not accepted by {0} contact(s): your tier or quota, as they see it, does not allow it yet',
    'No aceptado por {0} contacto(s): tu nivel o tu cuota, vistos por ellos, aún no lo permiten'
  ],
  'Signaler': [
    'Segnala',
    'Melden',
    'Mälde',
    'Report',
    'Denunciar'
  ],
  'Signaler ce post': [
    'Segnala questo post',
    'Diesen Beitrag melden',
    'Dä Bitrag mälde',
    'Report this post',
    'Denunciar esta publicación'
  ],
  'Il disparaîtra pour vous seul·e. Un jury tiré au sort autour de son auteur le jugera, sans savoir qui l\'a signalé.': [
    'Sparirà solo per te. Una giuria estratta a sorte attorno al suo autore lo giudicherà, senza sapere chi l\'ha segnalato.',
    'Er verschwindet nur für Sie. Eine um seinen Autor ausgeloste Jury beurteilt ihn, ohne zu wissen, wer ihn gemeldet hat.',
    'Er verschwindet nur für dich. E Jury, wo um de Autor usgloost wird, beurteilt en, ohni z wüsse, wer en gmeldet hät.',
    'It will disappear for you only. A jury drawn by lot around its author will judge it, without knowing who reported it.',
    'Desaparecerá solo para ti. Un jurado sorteado alrededor de su autor la juzgará, sin saber quién la denunció.'
  ],
  'Précision (facultatif)': [
    'Precisazione (facoltativa)',
    'Präzisierung (freiwillig)',
    'Präzisierig (freiwillig)',
    'Details (optional)',
    'Precisión (opcional)'
  ],
  'Haine ou mépris': [
    'Odio o disprezzo',
    'Hass oder Verachtung',
    'Hass oder Verachtig',
    'Hate or contempt',
    'Odio o desprecio'
  ],
  'Harcèlement': [
    'Molestie',
    'Belästigung',
    'Belästigung',
    'Harassment',
    'Acoso'
  ],
  'Arnaque': [
    'Truffa',
    'Betrug',
    'Betrug',
    'Scam',
    'Estafa'
  ],
  'Fausse information': [
    'Informazione falsa',
    'Falschinformation',
    'Falschi Information',
    'False information',
    'Información falsa'
  ],
  'Violence': [
    'Violenza',
    'Gewalt',
    'Gwalt',
    'Violence',
    'Violencia'
  ],
  'Autre': [
    'Altro',
    'Anderes',
    'Öppis anders',
    'Other',
    'Otro'
  ],
  'Jugé acceptable': [
    'Giudicato accettabile',
    'Als akzeptabel beurteilt',
    'Als akzeptabel beurteilt',
    'Judged acceptable',
    'Juzgado aceptable'
  ],
  'Retiré par un jury': [
    'Rimosso da una giuria',
    'Von einer Jury entfernt',
    'Vo ere Jury entfernt',
    'Removed by a jury',
    'Retirado por un jurado'
  ],
  'Modification demandée : « {0} »': [
    'Modifica richiesta: «{0}»',
    'Änderung verlangt: «{0}»',
    'Änderig verlangt: «{0}»',
    'Edit requested: “{0}”',
    'Modificación pedida: «{0}»'
  ],
  'Signalé : un jury de {0} personnes est convoqué par courrier scellé. Le post disparaît pour vous ; la décision arrivera en quelques heures.': [
    'Segnalato: una giuria di {0} persone è convocata per posta sigillata. Il post sparisce per te; la decisione arriverà in poche ore.',
    'Gemeldet: Eine Jury aus {0} Personen wird per versiegelter Post einberufen. Der Beitrag verschwindet für Sie; die Entscheidung kommt in einigen Stunden.',
    'Gmeldet: E Jury vo {0} Persone wird per versiglete Poscht ufbote. De Bitrag verschwindet für dich; d Entscheidig chunnt i es paar Stund.',
    'Reported: a jury of {0} people is convened by sealed mail. The post disappears for you; the decision will come within hours.',
    'Denunciado: un jurado de {0} personas es convocado por correo sellado. La publicación desaparece para ti; la decisión llegará en unas horas.'
  ],
  'Signalé : trop peu de personnes indépendantes autour de l\'auteur pour former un jury. Le post disparaît pour vous seul·e, personne n\'est sanctionné.': [
    'Segnalato: troppo poche persone indipendenti attorno all\'autore per formare una giuria. Il post sparisce solo per te, nessuno viene sanzionato.',
    'Gemeldet: zu wenige unabhängige Personen um den Autor, um eine Jury zu bilden. Der Beitrag verschwindet nur für Sie, niemand wird bestraft.',
    'Gmeldet: z wenig unabhängigi Persone um de Autor, zum e Jury z bilde. De Bitrag verschwindet nur für dich, niemer wird bestraft.',
    'Reported: too few independent people around the author to form a jury. The post disappears for you only, nobody is sanctioned.',
    'Denunciado: demasiado pocas personas independientes alrededor del autor para formar un jurado. La publicación desaparece solo para ti, nadie es sancionado.'
  ],
  'Déjà signalé : le post reste masqué pour vous.': [
    'Già segnalato: il post resta nascosto per te.',
    'Bereits gemeldet: Der Beitrag bleibt für Sie ausgeblendet.',
    'Scho gmeldet: De Bitrag bliibt für dich versteckt.',
    'Already reported: the post stays hidden for you.',
    'Ya denunciado: la publicación sigue oculta para ti.'
  ],
  'Déjà jugé : il n\'est pas rejugé, mais il disparaît pour vous.': [
    'Già giudicato: non viene rigiudicato, ma sparisce per te.',
    'Bereits beurteilt: Er wird nicht erneut beurteilt, verschwindet aber für Sie.',
    'Scho beurteilt: Er wird nöd nomal beurteilt, verschwindet aber für dich.',
    'Already judged: it is not judged again, but it disappears for you.',
    'Ya juzgado: no se vuelve a juzgar, pero desaparece para ti.'
  ],
  'Demander une modification': [
    'Chiedi una modifica',
    'Änderung verlangen',
    'Änderig verlange',
    'Ask for an edit',
    'Pedir una modificación'
  ],
  'Que faudrait-il changer ?': [
    'Cosa bisognerebbe cambiare?',
    'Was müsste geändert werden?',
    'Was müesst me ändere?',
    'What should be changed?',
    '¿Qué habría que cambiar?'
  ],
  'Verdict signé : il repart, scellé, vers qui a ouvert le dossier.': [
    'Verdetto firmato: riparte, sigillato, verso chi ha aperto il fascicolo.',
    'Urteil signiert: Es geht versiegelt an die Person zurück, die den Fall eröffnet hat.',
    'Urteil signiert: Es gaht versiglet zrugg zu dere Person, wo de Fall eröffnet hät.',
    'Verdict signed: it travels back, sealed, to whoever opened the case.',
    'Veredicto firmado: vuelve, sellado, a quien abrió el caso.'
  ],
  'Jury': [
    'Giuria',
    'Jury',
    'Jury',
    'Jury',
    'Jurado'
  ],
  'Dossiers à juger': [
    'Fascicoli da giudicare',
    'Fälle zu beurteilen',
    'Fäll zum Beurteile',
    'Cases to judge',
    'Casos por juzgar'
  ],
  'Vous avez été tiré·e au sort parmi les personnes à deux rencontres de l\'auteur, sans lien avec lui ni avec qui a signalé. Jugez le contenu : 72 heures pour répondre.': [
    'Sei stato estratto a sorte tra le persone a due incontri dall\'autore, senza legami né con lui né con chi ha segnalato. Giudica il contenuto: 72 ore per rispondere.',
    'Sie wurden unter den Personen ausgelost, die zwei Begegnungen vom Autor entfernt sind, ohne Verbindung zu ihm oder zur meldenden Person. Beurteilen Sie den Inhalt: 72 Stunden für die Antwort.',
    'Du bisch under de Persone usgloost worde, wo zwöi Begegnige vom Autor ewäg sind, ohni Verbindig zu ihm oder zu dere Person, wo gmeldet hät. Beurteil de Inhalt: 72 Stund zum Antworte.',
    'You were drawn by lot among the people two meetings away from the author, with no tie to them or to the reporter. Judge the content: 72 hours to answer.',
    'Te ha tocado por sorteo entre las personas a dos encuentros del autor, sin vínculo con él ni con quien denunció. Juzga el contenido: 72 horas para responder.'
  ],
  'Aucun dossier. Un jour, vous serez peut-être tiré·e au sort pour juger le post de quelqu\'un que vous ne connaissez pas directement.': [
    'Nessun fascicolo. Un giorno forse sarai estratto a sorte per giudicare il post di qualcuno che non conosci direttamente.',
    'Kein Fall. Eines Tages werden Sie vielleicht ausgelost, um den Beitrag von jemandem zu beurteilen, den Sie nicht direkt kennen.',
    'Kein Fall. Eines Tages wirsch vilicht usgloost, zum de Bitrag vo öpperem z beurteile, wo du nöd diräkt kennsch.',
    'No case. One day you may be drawn by lot to judge the post of someone you do not know directly.',
    'Ningún caso. Algún día quizá te toque por sorteo juzgar la publicación de alguien a quien no conoces directamente.'
  ],
  'Motif : {0} · jury de {1} personnes': [
    'Motivo: {0} · giuria di {1} persone',
    'Grund: {0} · Jury aus {1} Personen',
    'Grund: {0} · Jury vo {1} Persone',
    'Reason: {0} · jury of {1} people',
    'Motivo: {0} · jurado de {1} personas'
  ],
  'Signalé par quelqu\'un qui a reçu ce post : son nom ne vous est jamais montré.': [
    'Segnalato da qualcuno che ha ricevuto questo post: il suo nome non ti viene mai mostrato.',
    'Gemeldet von jemandem, der diesen Beitrag erhalten hat: Sein Name wird Ihnen nie gezeigt.',
    'Gmeldet vo öpperem, wo dä Bitrag übercho hät: Sin Name wird dir nie zeigt.',
    'Reported by someone who received this post: their name is never shown to you.',
    'Denunciado por alguien que recibió esta publicación: su nombre nunca se te muestra.'
  ],
  'Votre verdict : {0}': [
    'Il tuo verdetto: {0}',
    'Ihr Urteil: {0}',
    'Dis Urteil: {0}',
    'Your verdict: {0}',
    'Tu veredicto: {0}'
  ],
  'Maintenir': [
    'Mantieni',
    'Beibehalten',
    'Behalte',
    'Keep',
    'Mantener'
  ],
  'Retirer': [
    'Rimuovi',
    'Entfernen',
    'Entferne',
    'Remove',
    'Retirar'
  ],
  'Décisions sur mes posts': [
    'Decisioni sui miei post',
    'Entscheidungen zu meinen Beiträgen',
    'Entscheidige zu mine Biiträg',
    'Decisions about my posts',
    'Decisiones sobre mis publicaciones'
  ],
  'Aucune décision sur vos posts.': [
    'Nessuna decisione sui tuoi post.',
    'Keine Entscheidung zu Ihren Beiträgen.',
    'Kei Entscheidig zu dine Biiträg.',
    'No decision about your posts.',
    'Ninguna decisión sobre tus publicaciones.'
  ],
  'Contestée : sans effet': [
    'Contestata: senza effetto',
    'Angefochten: ohne Wirkung',
    'Aagfochte: ohni Wirkig',
    'Contested: no effect',
    'Impugnada: sin efecto'
  ],
  'jury de {0} personnes': [
    'giuria di {0} persone',
    'Jury aus {0} Personen',
    'Jury vo {0} Persone',
    'jury of {0} people',
    'jurado de {0} personas'
  ],
  '{0} dossier(s) à juger': [
    '{0} fascicolo/i da giudicare',
    '{0} Fall/Fälle zu beurteilen',
    '{0} Fall/Fäll zum Beurteile',
    '{0} case(s) to judge',
    '{0} caso(s) por juzgar'
  ],
  'Dossiers à juger et décisions sur vos posts': [
    'Fascicoli da giudicare e decisioni sui tuoi post',
    'Fälle zu beurteilen und Entscheidungen zu Ihren Beiträgen',
    'Fäll zum Beurteile und Entscheidige zu dine Biiträg',
    'Cases to judge and decisions about your posts',
    'Casos por juzgar y decisiones sobre tus publicaciones'
  ],
  'post retiré par un jury': [
    'post rimosso da una giuria',
    'Beitrag von einer Jury entfernt',
    'Bitrag vo ere Jury entfernt',
    'post removed by a jury',
    'publicación retirada por un jurado'
  ],
  'modification demandée par un jury': [
    'modifica richiesta da una giuria',
    'Änderung von einer Jury verlangt',
    'Änderig vo ere Jury verlangt',
    'edit required by a jury',
    'modificación pedida por un jurado'
  ],
  'post retiré de votre filleul·e par un jury': [
    'post della persona che garantisci rimosso da una giuria',
    'Beitrag Ihres Schützlings von einer Jury entfernt',
    'Bitrag vo dim Schützling vo ere Jury entfernt',
    'post of your sponsee removed by a jury',
    'publicación de tu ahijado/a retirada por un jurado'
  ],
};

