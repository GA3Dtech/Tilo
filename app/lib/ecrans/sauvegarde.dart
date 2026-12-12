import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'corps_genre.dart';

const _nomFichier = 'tilo.sauvegarde';

/// Where the backup file goes: the app's folder on the shared storage when there
/// is one (Android: reachable over USB under Android/data), else its documents.
Future<String> cheminSauvegarde() async {
  Directory? dossier;
  try {
    dossier = await getExternalStorageDirectory();
  } catch (_) {
    // Not available on this platform.
  }
  dossier ??= await getApplicationDocumentsDirectory();
  return '${dossier.path}/$_nomFichier';
}

/// Asks for a passphrase (twice when `confirmer`). `null` if cancelled.
Future<String?> demanderPhrase(BuildContext context,
    {required bool confirmer}) async {
  final phrase = TextEditingController();
  final encore = TextEditingController();
  final min = phraseMin();
  final regle = tf('Au moins {0} caractères et 3 mots', [min]);
  String? erreur;
  var visible = false;
  return showDialog<String>(
    context: context,
    builder: (context) => StatefulBuilder(
      builder: (context, maj) => AlertDialog(
        title: Text(t('Phrase secrète')),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(
              controller: phrase,
              obscureText: !visible,
              autofocus: true,
              decoration: InputDecoration(
                  labelText: t('Phrase secrète'),
                  helperText: confirmer ? regle : null,
                  helperMaxLines: 2,
                  // Show what was typed: a backup phrase is long, a typo must be visible.
                  suffixIcon: IconButton(
                    tooltip: visible
                        ? t('Masquer la phrase')
                        : t('Afficher la phrase'),
                    icon: Icon(visible
                        ? Icons.visibility_off_outlined
                        : Icons.visibility_outlined),
                    onPressed: () => maj(() => visible = !visible),
                  )),
            ),
            if (confirmer)
              Align(
                alignment: Alignment.centerLeft,
                child: TextButton.icon(
                  icon: const Icon(Icons.casino_outlined),
                  label: Text(t('Proposer une phrase')),
                  onPressed: () => maj(() {
                    final p = proposerPhrase();
                    phrase.text = p;
                    encore.text = p;
                    visible = true;
                    erreur = t(
                        'Notez-la sur papier : sans elle, la sauvegarde est illisible.');
                  }),
                ),
              ),
            if (confirmer)
              TextField(
                controller: encore,
                obscureText: !visible,
                decoration: InputDecoration(labelText: t('Encore une fois')),
              ),
            if (erreur != null)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(erreur!,
                    style:
                        TextStyle(color: Theme.of(context).colorScheme.error)),
              ),
          ],
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(t('Annuler'))),
          FilledButton(
            onPressed: () {
              if (confirmer && !phraseAssezForte(phrase: phrase.text)) {
                maj(() => erreur = regle);
              } else if (confirmer && phrase.text != encore.text) {
                maj(() => erreur = t('Les deux phrases diffèrent.'));
              } else {
                Navigator.pop(context, phrase.text);
              }
            },
            child: Text(t('Valider')),
          ),
        ],
      ),
    ),
  );
}

/// Encrypted backup of identity, contacts, showcase and messages.
class SectionSauvegarde extends StatefulWidget {
  const SectionSauvegarde({super.key});

  @override
  State<SectionSauvegarde> createState() => _SectionSauvegardeState();
}

class _SectionSauvegardeState extends State<SectionSauvegarde> {
  String? _chemin;
  DateTime? _derniere;

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final chemin = await cheminSauvegarde();
    final fichier = File(chemin);
    final derniere =
        await fichier.exists() ? (await fichier.stat()).modified : null;
    if (mounted) {
      setState(() {
        _chemin = chemin;
        _derniere = derniere;
      });
    }
  }

  Future<void> _sauvegarder() async {
    final chemin = _chemin;
    if (chemin == null) return;
    final phrase = await demanderPhrase(context, confirmer: true);
    if (phrase == null || !mounted) return;
    final messager = ScaffoldMessenger.of(context);
    try {
      final octets = await sauvegarder(chemin: chemin, phrase: phrase);
      messager.showSnackBar(SnackBar(
          content: Text(tf('Sauvegarde chiffrée écrite ({0} Ko).',
              [(octets / 1024).ceil()]))));
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
    await _charger();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final derniere = _derniere;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ListTile(
          leading: const Icon(Icons.lock_outline),
          title: Text(t('Sauvegarde')),
          subtitle: Text(derniere == null
              ? t(
                  'Aucune sauvegarde. Sans elle (ni nœud perso), perdre son téléphone fait perdre ses contacts.')
              : tf(
                  'Dernière sauvegarde : {0}. Identité, contacts, vitrine et messages, chiffrés par votre phrase. Vous en êtes responsable.',
                  [dateCourte(derniere.millisecondsSinceEpoch)])),
        ),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16),
          child: Wrap(
            spacing: 8,
            children: [
              FilledButton.tonalIcon(
                icon: const Icon(Icons.save_outlined),
                label: Text(t('Sauvegarder')),
                onPressed: _chemin == null ? null : _sauvegarder,
              ),
              if (derniere != null)
                TextButton.icon(
                  icon: const Icon(Icons.copy),
                  label: Text(t('Copier le chemin du fichier')),
                  onPressed: () =>
                      Clipboard.setData(ClipboardData(text: _chemin!)),
                ),
            ],
          ),
        ),
        if (_chemin != null)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 4, 16, 0),
            child: Text(
                tf('Fichier : {0}. Copiez-le en lieu sûr (ordinateur, clé USB) : il permet de tout restaurer sur un nouveau téléphone.',
                    [_chemin]),
                style: discret),
          ),
      ],
    );
  }
}

/// Computers linked to this phone (remote control), with revocation.
class SectionOrdinateurs extends StatefulWidget {
  const SectionOrdinateurs({super.key});

  @override
  State<SectionOrdinateurs> createState() => _SectionOrdinateursState();
}

class _SectionOrdinateursState extends State<SectionOrdinateurs> {
  List<AppareilLieVue> _liste = [];

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final liste = await appareilsLies();
    if (mounted) setState(() => _liste = liste);
  }

  Future<void> _delier(AppareilLieVue a) async {
    final oui = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Délier cet ordinateur ?')),
        content: Text(tf(
            '« {0} » ne pourra plus rien lire ni faire en votre nom.',
            [a.nom])),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(t('Délier'))),
        ],
      ),
    );
    if (oui != true) return;
    try {
      await delierOrdinateur(cle: a.cle);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('$e')));
      }
    }
    await _charger();
  }

  @override
  Widget build(BuildContext context) {
    final discret = Theme.of(context)
        .textTheme
        .bodySmall
        ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ListTile(
          leading: const Icon(Icons.computer_outlined),
          title: Text(t('Ordinateurs liés')),
          subtitle: Text(_liste.isEmpty
              ? t('Aucun ordinateur lié.')
              : t('Chaque liaison expire après 30 jours ; déliez un ordinateur que vous n\'utilisez plus.')),
        ),
        for (final a in _liste)
          ListTile(
            contentPadding: const EdgeInsets.only(left: 72, right: 8),
            title: Text(a.nom),
            subtitle: Text(
                [
                  a.lectureSeule ? t('lecture seule') : t('accès complet'),
                  tf('expire le {0}', [dateCourte(a.expireLeMs.toInt())]),
                ].join(' · '),
                style: discret),
            trailing: TextButton(
                onPressed: () => _delier(a), child: Text(t('Délier'))),
          ),
      ],
    );
  }
}
