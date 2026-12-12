import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';
import 'package:image_picker/image_picker.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'score.dart';

const _groupes = ['Famille', 'Pro', 'Voisins', 'Connaissances'];
const _rayons = [2, 5, 10, 20];

/// Composer: a post (500 characters, an image or a small GIF), or, when the
/// score tier allows it, a discussion, an article or a votation; and the choice
/// of who sees it (groups and levels, radius, public topics).
class Rediger extends StatefulWidget {
  const Rediger({super.key});

  @override
  State<Rediger> createState() => _RedigerState();
}

class _RedigerState extends State<Rediger> {
  final _texte = TextEditingController();
  final _sujets = TextEditingController();
  final _titre = TextEditingController();
  final List<TextEditingController> _options = [
    TextEditingController(),
    TextEditingController(),
  ];
  final LimitesVue _limites = limitesPublication();

  /// "post", "discussion", "article" or "votation".
  String _genre = 'post';
  List<DroitVue> _droits = [];
  int _duree = 7;
  Uint8List? _fichier;
  String? _nomFichier;
  bool _relayable = true;
  final Map<String, int> _niveaux = {for (final g in _groupes) g: 0};
  int? _rayon;
  bool _enCours = false;

  /// Language of the post; defaults to the interface language.
  Langue _langue = langueUi.value;

  bool get _cerclesChoisis => _niveaux.values.any((n) => n > 0);

  @override
  void initState() {
    super.initState();
    droitsAvances().then((d) {
      if (mounted) setState(() => _droits = d);
    });
  }

  @override
  void dispose() {
    for (final c in [_texte, _sujets, _titre, ..._options]) {
      c.dispose();
    }
    super.dispose();
  }

  int get _limite => switch (_genre) {
        'article' => _limites.article,
        'votation' => _limites.question,
        _ => _limites.texte,
      };

  /// Discussions and votations cannot be relayed (the core decides it too).
  bool get _relaisPossible =>
      !_cerclesChoisis && (_genre == 'post' || _genre == 'article');

  bool get _avecImage => _genre == 'post' || _genre == 'article';

  bool _permis(DroitVue d) => d.quota > 0 && d.restants > 0;

  List<String> get _optionsRemplies => [
        for (final o in _options)
          if (o.text.trim().isNotEmpty) o.text.trim()
      ];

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
    final cercles = [
      for (final e in _niveaux.entries)
        if (e.value > 0) CercleVue(groupe: e.key, niveau: e.value),
    ];
    final sujets = _cerclesChoisis ? <String>[] : _listeSujets();
    try {
      if (_genre == 'post') {
        await publier(
          texte: _texte.text,
          fichier: _fichier,
          relayable: _relayable && _relaisPossible,
          cercles: cercles,
          rayonKm: _rayon,
          sujets: sujets,
          langue: _langue.code,
        );
      } else {
        await publierAvance(
          genre: _genre,
          titre: _titre.text,
          texte: _texte.text,
          options: _optionsRemplies,
          dureeJours: _duree,
          fichier: _avecImage ? _fichier : null,
          relayable: _relayable && _relaisPossible,
          cercles: cercles,
          rayonKm: _rayon,
          sujets: sujets,
          langue: _langue.code,
        );
      }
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
    final contenu = switch (_genre) {
      'discussion' ||
      'article' =>
        _titre.text.trim().isNotEmpty && _texte.text.trim().isNotEmpty,
      'votation' =>
        _texte.text.trim().isNotEmpty && _optionsRemplies.length >= 2,
      _ => _texte.text.trim().isNotEmpty || _fichier != null,
    };
    final peutPublier = !_enCours && contenu;
    final discret = Theme.of(context)
        .textTheme
        .bodySmall
        ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant);
    return Scaffold(
      appBar: AppBar(
        title: Text(_genre == 'post' ? t('Nouveau post') : nomGenre(_genre)),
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
          Text(t('Type de publication'),
              style: Theme.of(context).textTheme.titleSmall),
          const SizedBox(height: 6),
          Wrap(
            spacing: 8,
            runSpacing: 4,
            children: [
              ChoiceChip(
                label: Text(t('Post')),
                selected: _genre == 'post',
                onSelected: (_) => setState(() => _genre = 'post'),
              ),
              for (final d in _droits)
                ChoiceChip(
                  avatar: _permis(d)
                      ? null
                      : const Icon(Icons.lock_outline, size: 16),
                  label: Text(nomGenre(d.genre)),
                  selected: _genre == d.genre,
                  onSelected: _permis(d)
                      ? (_) => setState(() => _genre = d.genre)
                      : null,
                ),
            ],
          ),
          for (final d in _droits)
            if (_genre == d.genre || !_permis(d))
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Text('${nomGenre(d.genre)} : ${explicationDroit(d)}',
                    style: discret),
              ),
          const SizedBox(height: 12),
          if (_genre == 'discussion' || _genre == 'article') ...[
            TextField(
              controller: _titre,
              maxLength: _limites.titre,
              onChanged: (_) => setState(() {}),
              decoration: InputDecoration(
                labelText: t('Titre'),
                border: const OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 8),
          ],
          TextField(
            controller: _texte,
            maxLength: _limite,
            maxLines: _genre == 'article' ? 16 : 8,
            minLines: _genre == 'votation' ? 2 : 4,
            onChanged: (_) => setState(() {}),
            decoration: InputDecoration(
              hintText: switch (_genre) {
                'discussion' =>
                  t('Lancez la discussion : votre question ou votre idée.'),
                'article' => t('Votre article…'),
                'votation' => t('Votre question au groupe choisi'),
                _ =>
                  t('Quoi de neuf ? Les #hashtags aident à retrouver vos posts.'),
              },
              border: const OutlineInputBorder(),
            ),
          ),
          if (_genre == 'votation') ...[
            for (var i = 0; i < _options.length; i++)
              Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: TextField(
                  controller: _options[i],
                  maxLength: _limites.option,
                  onChanged: (_) => setState(() {}),
                  decoration: InputDecoration(
                    labelText: tf('Réponse possible {0}', [i + 1]),
                    border: const OutlineInputBorder(),
                    isDense: true,
                    counterText: '',
                    suffixIcon: _options.length > 2
                        ? IconButton(
                            icon: const Icon(Icons.close),
                            onPressed: () =>
                                setState(() => _options.removeAt(i).dispose()),
                          )
                        : null,
                  ),
                ),
              ),
            if (_options.length < _limites.optionsMax)
              Align(
                alignment: Alignment.centerLeft,
                child: TextButton.icon(
                  icon: const Icon(Icons.add),
                  label: Text(t('Ajouter une réponse possible')),
                  onPressed: () =>
                      setState(() => _options.add(TextEditingController())),
                ),
              ),
            SizedBox(
              width: 200,
              child: DropdownButtonFormField<int>(
                initialValue: _duree,
                decoration: InputDecoration(
                    labelText: t('Durée'),
                    border: const OutlineInputBorder(),
                    isDense: true),
                items: [
                  for (var j = 1; j <= 14; j++)
                    DropdownMenuItem(
                        value: j,
                        child:
                            Text(tf(j == 1 ? '{0} jour' : '{0} jours', [j]))),
                ],
                onChanged: (v) => setState(() => _duree = v ?? 7),
              ),
            ),
            const SizedBox(height: 12),
          ],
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
          if (!_avecImage)
            const SizedBox.shrink()
          else if (_fichier != null)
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
          if (_nomFichier != null && _avecImage)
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
          if (_genre == 'post' || _genre == 'article')
            SwitchListTile(
              title: Text(t('Autoriser le relais')),
              subtitle: Text(_cerclesChoisis
                  ? t('Réservé à des groupes : pas de relais')
                  : t('Vos contacts pourront le relayer plus loin')),
              value: _relayable && _relaisPossible,
              onChanged: _relaisPossible
                  ? (v) => setState(() => _relayable = v)
                  : null,
            ),
        ],
      ),
    );
  }
}
