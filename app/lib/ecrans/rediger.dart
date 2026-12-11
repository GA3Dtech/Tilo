import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';
import 'package:image_picker/image_picker.dart';

import '../src/rust/api/reseau.dart';

const _groupes = ['Famille', 'Pro', 'Voisins', 'Connaissances'];
const _rayons = [2, 5, 10, 20];

/// Rédaction d'un post : 500 caractères, une image ou un petit GIF,
/// et le choix de qui le voit (groupes et niveaux, rayon, sujets publics).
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

  bool get _cerclesChoisis => _niveaux.values.any((n) => n > 0);

  String get _resume {
    final parties = <String>[
      for (final e in _niveaux.entries)
        if (e.value > 0) '${e.key} ${e.value}',
      if (_rayon != null) '$_rayon km à la ronde',
    ];
    if (parties.isEmpty) parties.add('Tous mes contacts');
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
    // Pas de redimensionnement ici : c'est le cœur Rust qui allège l'image ou le GIF.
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
        title: const Text('Nouveau post'),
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
                  : const Text('Publier'),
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
            decoration: const InputDecoration(
              hintText:
                  'Quoi de neuf ? Les #hashtags aident à retrouver vos posts.',
              border: OutlineInputBorder(),
            ),
          ),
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
              label: const Text('Ajouter une image ou un GIF'),
              onPressed: _choisirImage,
            ),
          if (_nomFichier != null)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text('$_nomFichier — sera allégé automatiquement',
                  style: Theme.of(context).textTheme.bodySmall),
            ),
          const SizedBox(height: 16),
          Text('Qui le voit ?', style: Theme.of(context).textTheme.titleMedium),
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
                        labelText: g,
                        border: const OutlineInputBorder(),
                        isDense: true),
                    items: const [
                      DropdownMenuItem(value: 0, child: Text('—')),
                      DropdownMenuItem(value: 1, child: Text('Niveau 1')),
                      DropdownMenuItem(value: 2, child: Text('Jusqu\'au 2')),
                      DropdownMenuItem(value: 3, child: Text('Jusqu\'au 3')),
                    ],
                    onChanged: (v) => setState(() => _niveaux[g] = v ?? 0),
                  ),
                ),
              SizedBox(
                width: 160,
                child: DropdownButtonFormField<int?>(
                  initialValue: _rayon,
                  decoration: const InputDecoration(
                      labelText: 'À la ronde',
                      border: OutlineInputBorder(),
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
            decoration: const InputDecoration(
              labelText: 'Publier aussi sur un sujet public (ex. rust, jardin)',
              border: OutlineInputBorder(),
              isDense: true,
            ),
          ),
          const SizedBox(height: 8),
          Text('Destinataires : $_resume',
              style: Theme.of(context).textTheme.bodySmall),
          SwitchListTile(
            title: const Text('Autoriser le relais'),
            subtitle: Text(_cerclesChoisis
                ? 'Réservé à des groupes : pas de relais'
                : 'Vos contacts pourront le relayer plus loin'),
            value: _relayable && !_cerclesChoisis,
            onChanged:
                _cerclesChoisis ? null : (v) => setState(() => _relayable = v),
          ),
        ],
      ),
    );
  }
}
