import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';

/// Translated name of an advanced publication kind ("discussion", "article", "votation").
String nomGenre(String code) => switch (code) {
      'discussion' => t('Discussion'),
      'article' => t('Article'),
      'votation' => t('Votation'),
      _ => t('Post'),
    };

/// "2 left this week" or "Unlocked at the Linden tier: 35 points to go".
String explicationDroit(DroitVue d) {
  if (d.quota == 0) {
    return tf(
        'Débloqué au palier « {0} » : encore {1} points. On peut plus quand on fait bien.',
        [t(d.palierRequis), d.pointsManquants]);
  }
  if (d.restants == 0) {
    return tf('Quota atteint : {0} par semaine à votre palier.', [d.quota]);
  }
  return tf('Encore {0} sur {1} cette semaine. À utiliser avec réflexion.',
      [d.restants, d.quota]);
}

/// Experience score: tier, progress to the next one, what it unlocks, quotas left.
class SectionScore extends StatelessWidget {
  const SectionScore(
      {super.key,
      required this.score,
      required this.droits,
      required this.paliers});

  final ScoreVue score;
  final List<DroitVue> droits;
  final List<PalierVue> paliers;

  String _date(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    return '${d.day}.${d.month}.${d.year}';
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final points = score.points.toInt();
    final seuil = score.seuilSuivant?.toInt();
    // Progress within the current tier, from its threshold to the next one.
    final actuel = paliers.where((p) => p.actuel).firstOrNull;
    final debut = actuel?.seuil?.toInt() ?? 0;
    final progres = (seuil == null || seuil <= debut)
        ? 1.0
        : ((points - debut) / (seuil - debut)).clamp(0.0, 1.0);
    final bloque = score.bloqueJusquMs;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
          child: Text(t('Score d\'expérience'),
              style: theme.textTheme.titleMedium),
        ),
        ListTile(
          leading: const Icon(Icons.park_outlined),
          title: Text(t(score.palier), style: theme.textTheme.titleLarge),
          subtitle: Text(tf('{0} points', [points])),
        ),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              LinearProgressIndicator(value: progres),
              const SizedBox(height: 4),
              Text(
                score.palierSuivant == null
                    ? t('Palier le plus haut atteint.')
                    : tf('Prochain palier : « {0} » à {1} points.',
                        [t(score.palierSuivant!), seuil]),
                style: discret,
              ),
              const SizedBox(height: 4),
              Text(
                  tf('Vitrine : {0} sur {1} places utilisées.', [
                    score.vitrineUtilisee,
                    score.capaciteVitrine,
                  ]),
                  style: discret),
              Text(
                  t('Le score monte avec une participation régulière (10 points par jour au plus) et quand on vous parraine ; il baisse si un post est retiré après un signalement.'),
                  style: discret),
              if (bloque != null)
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Text(
                      tf('Compte bloqué jusqu\'au {0}.',
                          [_date(bloque.toInt())]),
                      style: discret?.copyWith(
                          color: theme.colorScheme.error,
                          fontWeight: FontWeight.w700)),
                ),
            ],
          ),
        ),
        const SizedBox(height: 8),
        for (final d in droits)
          ListTile(
            dense: true,
            leading: Icon(
                d.quota == 0
                    ? Icons.lock_outline
                    : (d.restants > 0
                        ? Icons.check_circle_outline
                        : Icons.hourglass_empty),
                color: d.quota > 0 && d.restants > 0
                    ? theme.colorScheme.primary
                    : theme.colorScheme.onSurfaceVariant),
            title: Text(nomGenre(d.genre)),
            subtitle: Text(explicationDroit(d)),
          ),
        ExpansionTile(
          title: Text(t('Les paliers')),
          children: [
            for (final p in paliers)
              ListTile(
                dense: true,
                selected: p.actuel,
                leading:
                    Icon(p.actuel ? Icons.arrow_right : Icons.park_outlined),
                title: Text(p.seuil == null
                    ? tf('{0} · score négatif', [t(p.nom)])
                    : tf('{0} · dès {1} points', [t(p.nom), p.seuil])),
                subtitle: Text([
                  tf('{0} places en vitrine', [p.capaciteVitrine]),
                  if (p.discussionsSemaine > 0)
                    tf('{0} discussion(s) par semaine', [p.discussionsSemaine]),
                  if (p.articlesSemaine > 0)
                    tf('{0} article(s) par semaine', [p.articlesSemaine]),
                  if (p.votationsSemaine > 0)
                    tf('{0} votation(s) par semaine', [p.votationsSemaine]),
                ].join(' · ')),
              ),
          ],
        ),
        if (score.sanctions.isNotEmpty)
          ExpansionTile(
            title: Text(t('Sanctions')),
            children: [
              for (final s in score.sanctions)
                ListTile(
                  dense: true,
                  title: Text(s.motif),
                  subtitle: Text(_date(s.horodatageMs.toInt())),
                  trailing: Text('${s.points}'),
                ),
            ],
          ),
      ],
    );
  }
}
