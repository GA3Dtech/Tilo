import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';

/// Public channels: topics (#hashtags) and "Around me" (the neighbourhood).
class Canaux extends StatefulWidget {
  const Canaux({super.key});

  @override
  State<Canaux> createState() => _CanauxState();
}

class _CanauxState extends State<Canaux> {
  final _champ = TextEditingController();
  List<String> _suivis = [];
  List<String> _publies = [];
  int? _rayon;

  @override
  void initState() {
    super.initState();
    _charger();
  }

  @override
  void dispose() {
    _champ.dispose();
    super.dispose();
  }

  Future<void> _charger() async {
    final suivis = await sujetsSuivis();
    final publies = await sujetsPublies();
    final rayon = await quartier();
    if (mounted) {
      setState(() {
        _suivis = suivis;
        _publies = publies;
        _rayon = rayon;
      });
    }
  }

  Future<void> _agir(Future<void> Function() action) async {
    try {
      await action();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('$e')));
      }
    }
    await _charger();
  }

  Future<void> _suivre() async {
    final sujet = _champ.text.replaceAll('#', '').trim();
    if (sujet.isEmpty) return;
    _champ.clear();
    await _agir(() => suivreSujet(sujet: sujet, oui: true));
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    return RefreshIndicator(
      onRefresh: _charger,
      child: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card(
            color: theme.colorScheme.surfaceContainerHighest,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Row(
                children: [
                  const Icon(Icons.info_outline),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(t(
                        'Aperçu : vos choix sont enregistrés, mais les sujets et « Autour de moi » ne circulent pas encore sur le vrai réseau. Pour l\'instant, seuls les posts de vos contacts vous parviennent.')),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 16),
          Text(t('Sujets suivis'), style: theme.textTheme.titleMedium),
          const SizedBox(height: 4),
          Text(
              t('Les posts publiés sur ces sujets vous arrivent, même de gens que vous ne connaissez pas (tous parrainés).'),
              style: discret),
          const SizedBox(height: 8),
          Wrap(
            spacing: 8,
            runSpacing: 4,
            children: [
              for (final s in _suivis)
                InputChip(
                  label: Text('#$s'),
                  tooltip: t('Ne plus suivre'),
                  onDeleted: () =>
                      _agir(() => suivreSujet(sujet: s, oui: false)),
                ),
              if (_suivis.isEmpty)
                Text(t('Aucun sujet suivi.'), style: discret),
            ],
          ),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _champ,
                  textInputAction: TextInputAction.done,
                  onSubmitted: (_) => _suivre(),
                  decoration: InputDecoration(
                    prefixText: '#',
                    hintText: t('rust, jardin, vélo…'),
                    border: const OutlineInputBorder(),
                    isDense: true,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              FilledButton(onPressed: _suivre, child: Text(t('Suivre'))),
            ],
          ),
          if (_publies.isNotEmpty) ...[
            const SizedBox(height: 12),
            Text(
                tf('Vous publiez sur : {0}',
                    [_publies.map((s) => '#$s').join(', ')]),
                style: discret),
          ],
          const SizedBox(height: 24),
          Text(t('Autour de moi'), style: theme.textTheme.titleMedium),
          const SizedBox(height: 4),
          Text(
              t('Recevez les posts publiés « à la ronde » par des voisins parrainés, dans le rayon choisi.'),
              style: discret),
          const SizedBox(height: 8),
          SizedBox(
            width: 220,
            child: DropdownButtonFormField<int?>(
              key: ValueKey(_rayon),
              initialValue: _rayon,
              decoration: InputDecoration(
                  labelText: t('Rayon'),
                  border: const OutlineInputBorder(),
                  isDense: true),
              items: [
                DropdownMenuItem(value: null, child: Text(t('Désactivé'))),
                for (final r in rayonsKm())
                  DropdownMenuItem(value: r, child: Text('$r km')),
              ],
              onChanged: (r) => _agir(() => suivreQuartier(rayonKm: r)),
            ),
          ),
        ],
      ),
    );
  }
}
