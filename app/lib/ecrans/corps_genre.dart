import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';

/// "1 reply" / "3 replies", "1 voter" / "3 voters".
String pluriel(int n, String un, String plusieurs) =>
    tf(n == 1 ? un : plusieurs, [n]);

String dateCourte(int ms) {
  final d = DateTime.fromMillisecondsSinceEpoch(ms);
  return '${d.day}.${d.month}.${d.year}';
}

/// Text of an article: the beginning, with "Read more" to unfold it.
class TexteArticle extends StatefulWidget {
  const TexteArticle({super.key, required this.texte});

  final String texte;

  @override
  State<TexteArticle> createState() => _TexteArticleState();
}

class _TexteArticleState extends State<TexteArticle> {
  static const _apercu = 400;
  bool _deplie = false;

  @override
  Widget build(BuildContext context) {
    final style = Theme.of(context).textTheme.bodyLarge;
    final long = widget.texte.characters.length > _apercu;
    final texte = (_deplie || !long)
        ? widget.texte
        : '${widget.texte.characters.take(_apercu)}…';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(texte, style: style),
        if (long)
          TextButton(
            onPressed: () => setState(() => _deplie = !_deplie),
            child: Text(_deplie ? t('Réduire') : t('Lire la suite')),
          ),
      ],
    );
  }
}

/// Replies of a discussion, and a field to reply.
class FilDiscussion extends StatefulWidget {
  const FilDiscussion({super.key, required this.post, required this.aChange});

  final PostVue post;
  final VoidCallback aChange;

  @override
  State<FilDiscussion> createState() => _FilDiscussionState();
}

class _FilDiscussionState extends State<FilDiscussion> {
  final _champ = TextEditingController();
  bool _envoi = false;

  @override
  void dispose() {
    _champ.dispose();
    super.dispose();
  }

  Future<void> _repondre() async {
    final texte = _champ.text.trim();
    if (texte.isEmpty) return;
    setState(() => _envoi = true);
    final messager = ScaffoldMessenger.of(context);
    try {
      await repondre(id: widget.post.id, texte: texte);
      _champ.clear();
      widget.aChange();
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    } finally {
      if (mounted) setState(() => _envoi = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final reponses = widget.post.reponses;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const SizedBox(height: 8),
        Text(pluriel(reponses.length, '{0} réponse', '{0} réponses'),
            style: discret),
        for (final r in reponses)
          Container(
            width: double.infinity,
            margin: const EdgeInsets.only(top: 6),
            padding: const EdgeInsets.fromLTRB(10, 6, 10, 6),
            decoration: BoxDecoration(
              border: Border(
                  left: BorderSide(
                      color: theme.colorScheme.primary.withValues(alpha: 0.5),
                      width: 3)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                    r.deMoi
                        ? t('Vous')
                        : r.auteur.split(' ').firstOrNull ?? r.auteur,
                    style: theme.textTheme.labelLarge),
                Text(r.texte),
              ],
            ),
          ),
        Row(
          children: [
            Expanded(
              child: TextField(
                controller: _champ,
                maxLength: limitesPublication().texte,
                minLines: 1,
                maxLines: 4,
                decoration: InputDecoration(
                  hintText: t('Votre réponse…'),
                  isDense: true,
                  counterText: '',
                ),
              ),
            ),
            TextButton(
              onPressed: _envoi ? null : _repondre,
              child: Text(t('Répondre')),
            ),
          ],
        ),
      ],
    );
  }
}

/// A votation: buttons to vote while open; the count once closed.
class BulletinVotation extends StatelessWidget {
  const BulletinVotation(
      {super.key, required this.post, required this.aChange});

  final PostVue post;
  final VoidCallback aChange;

  @override
  Widget build(BuildContext context) {
    final v = post.votation;
    if (v == null) return const SizedBox.shrink();
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final total = v.voix.fold<int>(0, (s, x) => s + x);
    final peutVoter = !v.cloturee && v.monChoix == null;
    final votants = pluriel(v.votants, '{0} votant', '{0} votants');
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: 8),
        for (var i = 0; i < v.options.length; i++)
          Padding(
            padding: const EdgeInsets.only(bottom: 6),
            child: peutVoter
                ? OutlinedButton(
                    onPressed: () async {
                      final messager = ScaffoldMessenger.of(context);
                      try {
                        await voter(id: post.id, choix: i);
                        messager.showSnackBar(SnackBar(
                            content: Text(t(
                                'Vote enregistré : il part avec la prochaine synchronisation.'))));
                        aChange();
                      } catch (e) {
                        messager.showSnackBar(SnackBar(content: Text('$e')));
                      }
                    },
                    child: Text(v.options[i]),
                  )
                : _Resultat(
                    option: v.options[i],
                    choisi: v.monChoix == i,
                    voix: i < v.voix.length ? v.voix[i] : null,
                    total: total,
                  ),
          ),
        Text(
            v.cloturee
                ? tf('Votation close · {0}', [votants])
                : tf('Ouverte jusqu\'au {0} · {1}',
                    [dateCourte(v.clotureMs.toInt()), votants]),
            style: discret),
        if (v.monBulletinOmis)
          Text(t("Votre bulletin manque dans le résultat signé par l'auteur : il n'a pas été compté."),
              style: TextStyle(color: theme.colorScheme.error)),
        if (!v.cloturee)
          Text(
              t('Les résultats s\'affichent à la clôture : chacun vote sans suivre la foule.'),
              style: discret),
      ],
    );
  }
}

class _Resultat extends StatelessWidget {
  const _Resultat(
      {required this.option,
      required this.choisi,
      required this.voix,
      required this.total});

  final String option;
  final bool choisi;
  final int? voix;
  final int total;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final part = voix == null || total == 0 ? 0.0 : voix! / total;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            if (choisi)
              Icon(Icons.check, size: 16, color: theme.colorScheme.primary),
            Expanded(
                child: Text(option,
                    style: choisi
                        ? const TextStyle(fontWeight: FontWeight.w700)
                        : null)),
            if (voix != null) Text('$voix · ${(part * 100).round()} %'),
          ],
        ),
        if (voix != null)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: LinearProgressIndicator(value: part),
          ),
      ],
    );
  }
}
