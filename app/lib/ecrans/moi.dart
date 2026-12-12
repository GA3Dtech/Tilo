import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'score.dart';

/// "Me": my profile and settings.
class Moi extends StatefulWidget {
  const Moi({super.key, required this.profil});

  final Profil profil;

  @override
  State<Moi> createState() => _MoiState();
}

class _MoiState extends State<Moi> {
  bool _pause = false;
  ScoreVue? _score;
  List<DroitVue> _droits = [];
  List<PalierVue> _paliers = [];

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final pause = await enPause();
    final s = await score();
    final droits = await droitsAvances();
    final liste = await paliers();
    if (mounted) {
      setState(() {
        _pause = pause;
        _score = s;
        _droits = droits;
        _paliers = liste;
      });
    }
  }

  Future<void> _basculerPause(bool actif) async {
    await mettreEnPause(oui: !actif);
    await _charger();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(t('Moi')), actions: const [BoutonLangue()]),
      body: RefreshIndicator(
        onRefresh: _charger,
        child: ListView(
          padding: const EdgeInsets.symmetric(vertical: 8),
          children: [
            ListTile(
              leading: CircleAvatar(
                  child:
                      Text(widget.profil.nom.characters.first.toUpperCase())),
              title:
                  Text(widget.profil.nom, style: theme.textTheme.titleMedium),
              subtitle: Text(tf('Zone {0} · clé {1}',
                  [widget.profil.zone, widget.profil.cleCourte])),
            ),
            const Divider(),
            if (_score != null)
              SectionScore(score: _score!, droits: _droits, paliers: _paliers),
            const Divider(),
            SwitchListTile(
              secondary: const Icon(Icons.visibility_outlined),
              title: Text(_pause ? t('Profil en pause') : t('Profil actif')),
              subtitle: Text(_pause
                  ? t('Personne ne voit vos posts ni votre profil.')
                  : t('Un geste suffit pour tout masquer, et tout revient ensuite.')),
              value: !_pause,
              onChanged: _basculerPause,
            ),
            ListTile(
              leading: const Icon(Icons.translate),
              title: Text(t('Langue de l\'interface')),
              subtitle: Text(langueUi.value.nomNatif),
              trailing: const BoutonLangue(),
            ),
          ],
        ),
      ),
    );
  }
}
