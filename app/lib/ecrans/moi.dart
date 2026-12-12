import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../mise_a_jour.dart';
import '../theme.dart';
import 'tutoriel.dart';
import '../src/rust/api/reseau.dart';
import 'journal.dart';
import 'jury.dart';
import 'noeud_perso.dart';
import 'sauvegarde.dart';
import 'score.dart';
import 'vitrine.dart';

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
  List<String> _parrains = [];
  int _aJuger = 0;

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
    final parrains = await mesParrains();
    final aJuger =
        (await dossiersAJuger()).where((d) => d.monChoix == null).length;
    if (mounted) {
      setState(() {
        _pause = pause;
        _score = s;
        _droits = droits;
        _paliers = liste;
        _parrains = parrains;
        _aJuger = aJuger;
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
            ListTile(
              leading: const Icon(Icons.star_outline),
              title: Text(t('Ma vitrine')),
              subtitle:
                  Text(t('Vos posts gardés en avant, et vos posts du moment.')),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => ouvrirPersonne(context, null),
            ),
            ListTile(
              leading: const Icon(Icons.verified_user_outlined),
              title: Text(t('Mes parrains')),
              subtitle: Text(_parrains.isEmpty
                  ? t('Personne ne s\'est encore porté garant de vous. Demandez à un proche rencontré en vrai de vous parrainer, puis scannez son code dans l\'onglet Réseau.')
                  : _parrains.join(', ')),
            ),
            ListTile(
              leading: const Icon(Icons.gavel_outlined),
              title: Text(t('Jury')),
              subtitle: Text(_aJuger > 0
                  ? tf('{0} dossier(s) à juger', [_aJuger])
                  : t('Dossiers à juger et décisions sur vos posts')),
              trailing: _aJuger > 0
                  ? Badge(label: Text('$_aJuger'))
                  : const Icon(Icons.chevron_right),
              onTap: () => Navigator.of(context)
                  .push(MaterialPageRoute(builder: (_) => const EcranJury()))
                  .then((_) => _charger()),
            ),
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
              leading: Icon(iconeTheme(themeUi.value)),
              title: Text(t('Apparence')),
              subtitle: Text(nomTheme(themeUi.value)),
              trailing: const BoutonTheme(),
            ),
            ListTile(
              leading: const Icon(Icons.translate),
              title: Text(t('Langue de l\'interface')),
              subtitle: Text(langueUi.value.nomNatif),
              trailing: const BoutonLangue(),
            ),
            const Divider(),
            ListTile(
              leading: const Icon(Icons.dns_outlined),
              title: Text(t('Nœud perso')),
              subtitle: Text(t(
                  'Un appareil chez vous qui prend le relais quand le téléphone dort.')),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => Navigator.of(context)
                  .push(MaterialPageRoute(builder: (_) => const NoeudPerso())),
            ),
            ListTile(
              leading: const Icon(Icons.receipt_long_outlined),
              title: Text(t('Journal de synchro')),
              subtitle:
                  Text(t('Pour les tests : ce que chaque synchro a fait.')),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => Navigator.of(context)
                  .push(MaterialPageRoute(builder: (_) => const Journal())),
            ),
            const Divider(),
            const SectionSauvegarde(),
            const SizedBox(height: 8),
            const Divider(),
            const SectionOrdinateurs(),
            const Divider(),
            const SectionMiseAJour(),
            ListTile(
              leading: const Icon(Icons.help_outline),
              title: Text(t('Revoir la présentation')),
              trailing: const Icon(Icons.chevron_right),
              onTap: () => Navigator.of(context).push(MaterialPageRoute(
                  builder: (c) => Tutoriel(fini: () => Navigator.of(c).pop()))),
            ),
          ],
        ),
      ),
    );
  }
}
