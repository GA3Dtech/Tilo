import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';

/// Translated name of a report reason code.
String nomMotif(String code) => switch (code) {
      'haine' => t('Haine ou mépris'),
      'harcelement' => t('Harcèlement'),
      'arnaque' => t('Arnaque'),
      'fausse_information' => t('Fausse information'),
      'violence' => t('Violence'),
      _ => t('Autre'),
    };

/// Translated outcome of a jury decision.
String nomIssue(String issue, String? modification) => switch (issue) {
      'maintenir' => t('Jugé acceptable'),
      'retirer' => t('Retiré par un jury'),
      _ => tf('Modification demandée : « {0} »', [modification ?? '']),
    };

/// Reports a post: asks why, then tells what happens (jury or not).
Future<void> signalerPost(
    BuildContext context, PostVue post, VoidCallback aChange) async {
  final motifs = await motifsSignalement();
  if (!context.mounted) return;
  final precision = TextEditingController();
  String choisi = motifs.first;
  final ok = await showDialog<bool>(
    context: context,
    builder: (context) => StatefulBuilder(
      builder: (context, setState) => AlertDialog(
        title: Text(t('Signaler ce post')),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(t(
                  'Il disparaîtra pour vous seul·e. Un jury tiré au sort autour de son auteur le jugera, sans savoir qui l\'a signalé.')),
              const SizedBox(height: 8),
              for (final m in motifs)
                ListTile(
                  dense: true,
                  contentPadding: EdgeInsets.zero,
                  leading: Icon(choisi == m
                      ? Icons.radio_button_checked
                      : Icons.radio_button_unchecked),
                  title: Text(nomMotif(m)),
                  onTap: () => setState(() => choisi = m),
                ),
              TextField(
                controller: precision,
                maxLength: 200,
                decoration: InputDecoration(labelText: t('Précision (facultatif)')),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(t('Signaler'))),
        ],
      ),
    ),
  );
  if (ok != true || !context.mounted) return;
  final messager = ScaffoldMessenger.of(context);
  try {
    final issue = await signaler(
        id: post.id, motif: choisi, precision: precision.text.trim());
    final texte = switch (issue.split(':').first) {
      'jury' => tf(
          'Signalé : un jury de {0} personnes est convoqué par courrier scellé. Le post disparaît pour vous ; la décision arrivera en quelques heures.',
          [issue.split(':').last]),
      'pas_de_jury' => t(
          'Signalé : trop peu de personnes indépendantes autour de l\'auteur pour former un jury. Le post disparaît pour vous seul·e, personne n\'est sanctionné.'),
      'deja_en_cours' => t('Déjà signalé : le post reste masqué pour vous.'),
      _ => t('Déjà jugé : il n\'est pas rejugé, mais il disparaît pour vous.'),
    };
    messager.showSnackBar(SnackBar(content: Text(texte)));
    aChange();
  } catch (e) {
    messager.showSnackBar(SnackBar(content: Text('$e')));
  }
}

/// Cases I was drawn to judge, and decisions about my posts.
class EcranJury extends StatefulWidget {
  const EcranJury({super.key});

  @override
  State<EcranJury> createState() => _EcranJuryState();
}

class _EcranJuryState extends State<EcranJury> {
  List<DossierVue> _dossiers = [];
  List<DecisionVue> _decisions = [];

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final dossiers = await dossiersAJuger();
    final decisions = await decisionsSurMesPosts();
    if (mounted) {
      setState(() {
        _dossiers = dossiers;
        _decisions = decisions;
      });
    }
  }

  Future<void> _juger(DossierVue d, String choix) async {
    String? modification;
    if (choix == 'modifier') {
      final champ = TextEditingController();
      modification = await showDialog<String>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(t('Demander une modification')),
          content: TextField(
            controller: champ,
            maxLength: 200,
            decoration: InputDecoration(labelText: t('Que faudrait-il changer ?')),
          ),
          actions: [
            TextButton(
                onPressed: () => Navigator.pop(context),
                child: Text(t('Annuler'))),
            FilledButton(
                onPressed: () => Navigator.pop(context, champ.text.trim()),
                child: Text(t('Envoyer'))),
          ],
        ),
      );
      if (modification == null) return;
    }
    if (!mounted) return;
    final messager = ScaffoldMessenger.of(context);
    try {
      await juger(dossier: d.id, choix: choix, modification: modification);
      messager.showSnackBar(SnackBar(
          content: Text(t(
              'Verdict signé : il repart, scellé, vers qui a ouvert le dossier.'))));
      await _charger();
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    return Scaffold(
      appBar: AppBar(title: Text(t('Jury'))),
      body: RefreshIndicator(
        onRefresh: _charger,
        child: ListView(
          padding: const EdgeInsets.all(12),
          children: [
            Text(t('Dossiers à juger'), style: theme.textTheme.titleMedium),
            const SizedBox(height: 4),
            Text(
                t('Vous avez été tiré·e au sort parmi les personnes à deux rencontres de l\'auteur, sans lien avec lui ni avec qui a signalé. Jugez le contenu : 72 heures pour répondre.'),
                style: discret),
            if (_dossiers.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: Text(t(
                    'Aucun dossier. Un jour, vous serez peut-être tiré·e au sort pour juger le post de quelqu\'un que vous ne connaissez pas directement.')),
              ),
            for (final d in _dossiers)
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(12),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(d.auteur, style: theme.textTheme.titleSmall),
                      if (d.titre != null)
                        Text(d.titre!, style: theme.textTheme.titleMedium),
                      Text(d.texte),
                      const SizedBox(height: 6),
                      Text(
                          tf('Motif : {0} · jury de {1} personnes',
                              [nomMotif(d.motif), d.taille]),
                          style: discret),
                      if (d.precision.isNotEmpty)
                        Text(tf('« {0} »', [d.precision]), style: discret),
                      Text(
                          t('Signalé par quelqu\'un qui a reçu ce post : son nom ne vous est jamais montré.'),
                          style: discret),
                      if (d.monChoix != null)
                        Text(tf('Votre verdict : {0}', [nomIssue(d.monChoix!, null)]),
                            style: theme.textTheme.labelLarge)
                      else
                        Wrap(spacing: 6, children: [
                          OutlinedButton(
                              onPressed: () => _juger(d, 'maintenir'),
                              child: Text(t('Maintenir'))),
                          OutlinedButton(
                              onPressed: () => _juger(d, 'retirer'),
                              child: Text(t('Retirer'))),
                          OutlinedButton(
                              onPressed: () => _juger(d, 'modifier'),
                              child: Text(t('Demander une modification'))),
                        ]),
                    ],
                  ),
                ),
              ),
            const SizedBox(height: 16),
            Text(t('Décisions sur mes posts'), style: theme.textTheme.titleMedium),
            if (_decisions.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: Text(t('Aucune décision sur vos posts.')),
              ),
            for (final d in _decisions)
              ListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(d.texte, maxLines: 2, overflow: TextOverflow.ellipsis),
                subtitle: Text([
                  d.contestee
                      ? t('Contestée : sans effet')
                      : nomIssue(d.issue, d.modification),
                  tf('jury de {0} personnes', [d.jures]),
                ].join(' · ')),
              ),
          ],
        ),
      ),
    );
  }
}
