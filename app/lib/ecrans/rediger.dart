import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';
import 'package:image_picker/image_picker.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';

const _groupes = ['Famille', 'Pro', 'Voisins', 'Connaissances'];
const _rayons = [2, 5, 10, 20];

/// Post composer: 500 characters, an image or a small GIF,
/// and the choice of who sees it (groups and levels, radius, public topics).
class Rediger extends StatefulWidget {
  const Rediger({super.key});

  @override
  State<Rediger> createState() => _RedigerState();
}

class _RedigerState extends State<Rediger> {
  final _texte = TextEditingController();
  final _sujets = TextEditingController();
  final int _limite = limiteTexte();
  Uint8List? _fichier;
  String? _nomFichier;
  bool _relayable = true;
  final Map<String, int> _niveaux = {for (final g in _groupes) g: 0};
  int? _rayon;
  bool _enCours = false;

  /// Language of the post; defaults to the interface language.
  Langue _langue = langueUi.value;

  bool get _cerclesChoisis => _niveaux.values.any((n) => n > 0);

  String get _resume {
    final parties = <String>[
      for (final e in _niveaux.entries)
        if (e.value > 0) '${t(e.key)} ${e.value}',
      if (_rayon != null) tf('{0} km à la ronde', [_rayon]),
    ];
    if (parties.isEmpty) parties.add(t('Tous mes contacts'));
    for (final s in _listeSujets()) {
      parties.add('#$s');
    }
    return parties.join(' · ');
  }

  List<String> _listeSujets() => _sujets.text
      .split(RegExp(r'[,\s]+'))
      .map((s) => s.replaceAll('#', '').trim().toLowerCase())
      .where((s) => s.isNotEmpty)
      .toList();

  Future<void> _choisirImage() async {
    // No resizing here: the Rust core shrinks the image or GIF.
    final choix = await ImagePicker()
        .pickImage(source: ImageSource.gallery, requestFullMetadata: false);
    if (choix == null) return;
    final octets = await choix.readAsBytes();
    setState(() {
      _fichier = octets;
      _nomFichier = choix.name;
    });
  }

  Future<void> _publier() async {
    setState(() => _enCours = true);
    try {
      await publier(
        texte: _texte.text,
        fichier: _fichier,
        relayable: _relayable && !_cerclesChoisis,
        cercles: [
          for (final e in _niveaux.entries)
            if (e.value > 0) CercleVue(groupe: e.key, niveau: e.value),
        ],
        rayonKm: _rayon,
        sujets: _cerclesChoisis ? [] : _listeSujets(),
        langue: _langue.code,
      );
      if (mounted) Navigator.of(context).pop(true);
    } catch (e) {
      if (mounted)
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('$e')));
    } finally {
      if (mounted) setState(() => _enCours = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final peutPublier =
        !_enCours && (_texte.text.trim().isNotEmpty || _fichier != null);
    return Scaffold(
      appBar: AppBar(
        title: Text(t('Nouveau post')),
        actions: [
          Padding(
            padding: const EdgeInsets.only(right: 12),
            child: FilledButton(
              onPressed: peutPublier ? _publier : null,
              child: _enCours
                  ? const SizedBox(
                      height: 18,
                      width: 18,
                      child: CircularProgressIndicator(strokeWidth: 2))
                  : Text(t('Publier')),
            ),
          ),
        ],
      ),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          TextField(
            controller: _texte,
            maxLength: _limite,
            maxLines: 8,
            minLines: 4,
            autofocus: true,
            onChanged: (_) => setState(() {}),
            decoration: InputDecoration(
              hintText: t(
                  'Quoi de neuf ? Les #hashtags aident à retrouver vos posts.'),
              border: const OutlineInputBorder(),
            ),
          ),
          SizedBox(
            width: 240,
            child: DropdownButtonFormField<Langue>(
              initialValue: _langue,
              decoration: InputDecoration(
                  labelText: t('Langue de la publication'),
                  border: const OutlineInputBorder(),
                  isDense: true),
              items: [
                for (final l in Langue.values)
                  DropdownMenuItem(value: l, child: Text(l.nomNatif)),
              ],
              onChanged: (l) => setState(() => _langue = l ?? _langue),
            ),
          ),
          const SizedBox(height: 12),
          if (_fichier != null)
            Stack(
              children: [
                ClipRRect(
                  borderRadius: BorderRadius.circular(10),
                  child: Image.memory(_fichier!,
                      height: 200, width: double.infinity, fit: BoxFit.cover),
                ),
                Positioned(
                  right: 4,
                  top: 4,
                  child: IconButton.filledTonal(
                    icon: const Icon(Icons.close),
                    onPressed: () => setState(() {
                      _fichier = null;
                      _nomFichier = null;
                    }),
                  ),
                ),
              ],
            )
          else
            OutlinedButton.icon(
              icon: const Icon(Icons.image_outlined),
              label: Text(t('Ajouter une image ou un GIF')),
              onPressed: _choisirImage,
            ),
          if (_nomFichier != null)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text(
                  tf('{0} — sera allégé automatiquement', [_nomFichier]),
                  style: Theme.of(context).textTheme.bodySmall),
            ),
          const SizedBox(height: 16),
          Text(t('Qui le voit ?'),
              style: Theme.of(context).textTheme.titleMedium),
          const SizedBox(height: 8),
          Wrap(
            spacing: 12,
            runSpacing: 8,
            children: [
              for (final g in _groupes)
                SizedBox(
                  width: 160,
                  child: DropdownButtonFormField<int>(
                    initialValue: _niveaux[g],
                    decoration: InputDecoration(
                        labelText: t(g),
                        border: const OutlineInputBorder(),
                        isDense: true),
                    items: [
                      const DropdownMenuItem(value: 0, child: Text('—')),
                      DropdownMenuItem(value: 1, child: Text(t('Niveau 1'))),
                      DropdownMenuItem(value: 2, child: Text(t('Jusqu\'au 2'))),
                      DropdownMenuItem(value: 3, child: Text(t('Jusqu\'au 3'))),
                    ],
                    onChanged: (v) => setState(() => _niveaux[g] = v ?? 0),
                  ),
                ),
              SizedBox(
                width: 160,
                child: DropdownButtonFormField<int?>(
                  initialValue: _rayon,
                  decoration: InputDecoration(
                      labelText: t('À la ronde'),
                      border: const OutlineInputBorder(),
                      isDense: true),
                  items: [
                    const DropdownMenuItem(value: null, child: Text('—')),
                    for (final r in _rayons)
                      DropdownMenuItem(value: r, child: Text('$r km')),
                  ],
                  onChanged: (v) => setState(() => _rayon = v),
                ),
              ),
            ],
          ),
          const SizedBox(height: 12),
          TextField(
            controller: _sujets,
            enabled: !_cerclesChoisis,
            onChanged: (_) => setState(() {}),
            decoration: InputDecoration(
              labelText:
                  t('Publier aussi sur un sujet public (ex. rust, jardin)'),
              border: const OutlineInputBorder(),
              isDense: true,
            ),
          ),
          const SizedBox(height: 8),
          Text(tf('Destinataires : {0}', [_resume]),
              style: Theme.of(context).textTheme.bodySmall),
          SwitchListTile(
            title: Text(t('Autoriser le relais')),
            subtitle: Text(_cerclesChoisis
                ? t('Réservé à des groupes : pas de relais')
                : t('Vos contacts pourront le relayer plus loin')),
            value: _relayable && !_cerclesChoisis,
            onChanged:
                _cerclesChoisis ? null : (v) => setState(() => _relayable = v),
          ),
        ],
      ),
    );
  }
}
