import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import 'i18n.dart';

/// Updates of the test app, published as GitHub releases by `deploiement/publier_apk.sh`.
///
/// The app asks GitHub for the latest release (no identifier is sent, only the request itself),
/// compares its tag (`v0.7.3`) with its own version, and opens the APK link in the browser:
/// Android then offers to install it over the current app (same signing key).
/// Automatic checks happen at most once a day and can be turned off in Me.

const _depot = 'GA3Dtech/Tilo';
const _canal = MethodChannel('tilo/appli');

/// Download links of the latest APK, per processor family (see the release script).
String lienApk({bool ancienProcesseur = false}) =>
    'https://github.com/$_depot/releases/latest/download/'
    '${ancienProcesseur ? 'tilo-armv7.apk' : 'tilo.apk'}';

/// A newer version found on GitHub.
class NouvelleVersion {
  const NouvelleVersion(this.version, this.notes);
  final String version;
  final String notes;
}

Future<String> versionInstallee() async {
  try {
    return await _canal.invokeMethod<String>('version') ?? '0.0.0';
  } catch (_) {
    return '0.0.0';
  }
}

/// `"0.7.3"` → `[0, 7, 3]` (a leading `v` and any `+build` are ignored).
List<int> _numeros(String v) => v
    .replaceFirst(RegExp(r'^v'), '')
    .split('+')
    .first
    .split(RegExp(r'[.-]'))
    .map((p) => int.tryParse(p) ?? 0)
    .toList();

bool plusRecente(String candidate, String actuelle) {
  final a = _numeros(candidate), b = _numeros(actuelle);
  for (var i = 0; i < 3; i++) {
    final x = i < a.length ? a[i] : 0, y = i < b.length ? b[i] : 0;
    if (x != y) return x > y;
  }
  return false;
}

/// Asks GitHub for the latest release; `null` when up to date or unreachable.
Future<NouvelleVersion?> chercherMiseAJour() async {
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 10);
  try {
    final requete = await client.getUrl(
        Uri.parse('https://api.github.com/repos/$_depot/releases/latest'));
    requete.headers.set('Accept', 'application/vnd.github+json');
    requete.headers.set('User-Agent', 'Tilo');
    final reponse = await requete.close().timeout(const Duration(seconds: 15));
    if (reponse.statusCode != 200) return null;
    final json = jsonDecode(await reponse.transform(utf8.decoder).join())
        as Map<String, dynamic>;
    final tag = json['tag_name'] as String? ?? '';
    final actuelle = await versionInstallee();
    if (!plusRecente(tag, actuelle)) return null;
    return NouvelleVersion(
        tag.replaceFirst('v', ''), (json['body'] as String? ?? '').trim());
  } catch (_) {
    return null;
  } finally {
    client.close(force: true);
  }
}

/// Opens the right APK for this phone in the browser.
Future<void> telechargerMiseAJour() async {
  String abi = '';
  try {
    abi = await _canal.invokeMethod<String>('abi') ?? '';
  } catch (_) {}
  final ancien = abi.startsWith('armeabi');
  await _canal.invokeMethod('ouvrir', lienApk(ancienProcesseur: ancien));
}

// --- Automatic check, at most once a day ---

const _fichierReglage = 'mises_a_jour.txt';

Future<File> _fichier() async =>
    File('${(await getApplicationDocumentsDirectory()).path}/$_fichierReglage');

/// `auto` (on/off) and the time of the last check, in a small file.
Future<(bool, int)> _lire() async {
  try {
    final f = await _fichier();
    if (await f.exists()) {
      final parties = (await f.readAsString()).trim().split(' ');
      return (
        parties[0] != 'non',
        int.tryParse(parties.elementAtOrNull(1) ?? '') ?? 0
      );
    }
  } catch (_) {}
  return (true, 0);
}

Future<void> _ecrire(bool auto, int derniere) async {
  try {
    await (await _fichier()).writeAsString('${auto ? 'oui' : 'non'} $derniere');
  } catch (_) {}
}

Future<bool> verificationAutomatique() async => (await _lire()).$1;

Future<void> definirVerificationAutomatique(bool oui) async {
  final (_, derniere) = await _lire();
  await _ecrire(oui, derniere);
}

/// Called at start-up: checks once a day if allowed, and offers the update.
Future<void> verifierAuDemarrage(BuildContext context) async {
  final (auto, derniere) = await _lire();
  final maintenant = DateTime.now().millisecondsSinceEpoch;
  if (!auto || maintenant - derniere < 24 * 3600 * 1000) return;
  await _ecrire(auto, maintenant);
  final nouvelle = await chercherMiseAJour();
  if (nouvelle == null || !context.mounted) return;
  ScaffoldMessenger.of(context).showSnackBar(SnackBar(
    duration: const Duration(seconds: 12),
    content: Text(tf('Tilo {0} est disponible.', [nouvelle.version])),
    action: SnackBarAction(
        label: t('Mettre à jour'), onPressed: telechargerMiseAJour),
  ));
}

/// The "Update" section of Me: version, check now, automatic checks.
class SectionMiseAJour extends StatefulWidget {
  const SectionMiseAJour({super.key});

  @override
  State<SectionMiseAJour> createState() => _SectionMiseAJourState();
}

class _SectionMiseAJourState extends State<SectionMiseAJour> {
  String _version = '';
  bool _auto = true;
  bool _enCours = false;

  @override
  void initState() {
    super.initState();
    () async {
      final v = await versionInstallee();
      final a = await verificationAutomatique();
      if (mounted) {
        setState(() {
          _version = v;
          _auto = a;
        });
      }
    }();
  }

  Future<void> _verifier() async {
    setState(() => _enCours = true);
    final nouvelle = await chercherMiseAJour();
    if (!mounted) return;
    setState(() => _enCours = false);
    if (nouvelle == null) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
          content: Text(
              t('Vous avez la dernière version (ou GitHub ne répond pas).'))));
      return;
    }
    final oui = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(tf('Tilo {0} est disponible.', [nouvelle.version])),
        content: SingleChildScrollView(
          child: Text([
            if (nouvelle.notes.isNotEmpty) nouvelle.notes,
            t('Le fichier se télécharge dans le navigateur : ouvrez-le pour installer la mise à jour. Vos données sont gardées.'),
          ].join('\n\n')),
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: Text(t('Plus tard'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(t('Mettre à jour'))),
        ],
      ),
    );
    if (oui == true) await telechargerMiseAJour();
  }

  @override
  Widget build(BuildContext context) {
    return Column(children: [
      ListTile(
        leading: const Icon(Icons.system_update_outlined),
        title: Text(t('Mise à jour de l\'appli')),
        subtitle: Text(tf('Version installée : {0}', [_version])),
        trailing: _enCours
            ? const SizedBox(
                width: 24,
                height: 24,
                child: CircularProgressIndicator(strokeWidth: 2))
            : TextButton(onPressed: _verifier, child: Text(t('Vérifier'))),
      ),
      SwitchListTile(
        secondary: const SizedBox(width: 24),
        title: Text(t('Vérifier automatiquement (une fois par jour)')),
        subtitle: Text(
            t('Demande seulement à GitHub quelle est la dernière version.')),
        value: _auto,
        onChanged: (v) async {
          await definirVerificationAutomatique(v);
          setState(() => _auto = v);
        },
      ),
    ]);
  }
}
