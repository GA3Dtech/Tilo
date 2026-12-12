import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'corps_genre.dart';
import 'jury.dart';
import 'score.dart';
import 'vitrine.dart';

/// First name: "Anna Muster" → "Anna".
String prenom(String nom) => nom.split(' ').firstOrNull ?? nom;

/// The trust line of a post: how I know its author, and who vouches for them.
String ligneConfiance(PostVue post) {
  final nom = post.lienNom ?? '';
  final base = switch (post.lien) {
    'moi' => t('Vous'),
    'contact' => t('Contact direct'),
    'a_confirmer' => t('Contact direct · rencontre à confirmer'),
    'en_ligne' => t('Connu·e en ligne'),
    'via' => tf('Connu·e via {0}', [prenom(nom)]),
    'sujet' => tf('Inconnu·e · via #{0}', [nom]),
    'quartier' => t('Voisin·e · via « Autour de moi »'),
    _ => t('Inconnu·e'),
  };
  if (post.parrains.isEmpty || post.lien == 'via') return base;
  return tf(
      '{0} · parrainé·e par {1}', [base, post.parrains.map(prenom).join(', ')]);
}

/// A feed post, with its trust chain and actions.
class CartePost extends StatelessWidget {
  const CartePost({super.key, required this.post, required this.aChange});

  final PostVue post;

  /// Called after an action (relay, showcase, hide) to reload the feed.
  final VoidCallback aChange;

  String _quand() {
    final date = DateTime.fromMillisecondsSinceEpoch(post.horodatageMs.toInt());
    final ecart = DateTime.now().difference(date);
    if (ecart.inMinutes < 1) return t('à l\'instant');
    if (ecart.inHours < 1) return tf('il y a {0} min', [ecart.inMinutes]);
    if (ecart.inDays < 1) return tf('il y a {0} h', [ecart.inHours]);
    return '${date.day}.${date.month}.${date.year}';
  }

  String? _expiration() {
    final ms = post.expireDansMs.toInt();
    if (ms < 0) return null;
    final jours = ms ~/ 86400000;
    if (jours >= 1) return tf('expire dans {0} j', [jours]);
    return tf('expire dans {0} h', [ms ~/ 3600000]);
  }

  Future<void> _agir(BuildContext context, Future<void> Function() action,
      String reussite) async {
    final messager = ScaffoldMessenger.of(context);
    try {
      await action();
      messager.showSnackBar(SnackBar(content: Text(reussite)));
      aChange();
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  Future<void> _modifier(BuildContext context) async {
    final champ = TextEditingController(text: post.texte);
    final texte = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Modifier le post')),
        content: TextField(
            controller: champ,
            maxLines: 6,
            maxLength: post.genre == 'article'
                ? limitesPublication().article
                : limitesPublication().texte),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, champ.text),
              child: Text(t('Enregistrer'))),
        ],
      ),
    );
    if (texte != null && context.mounted) {
      await _agir(
          context,
          () => modifier(id: post.id, texte: texte).then((_) {}),
          t('Modifié : la nouvelle version remplace l\'ancienne partout'));
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final media = post.media;
    final estRelais = post.chaine.isNotEmpty;
    final expiration = _expiration();
    final langue = Langue.depuisCode(post.langue);
    return Card(
      margin: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (estRelais)
              Text(tf('↻ Relayé par {0}', [post.chaine.join(' → ')]),
                  style: discret),
            if (post.commentaire != null)
              Text(tf('« {0} »', [post.commentaire]),
                  style: discret?.copyWith(fontStyle: FontStyle.italic)),
            Row(
              children: [
                // Tap the author to open their page (showcase and current posts).
                InkWell(
                  onTap: () => ouvrirPersonne(context, post.cleAuteur),
                  child: Text(
                      post.deMoi && !estRelais ? t('Vous') : post.auteur,
                      style: theme.textTheme.titleSmall),
                ),
                const SizedBox(width: 8),
                Text('· ${_quand()}', style: discret),
                const Spacer(),
                if (langue != null)
                  Tooltip(
                    message: tf('Langue : {0}', [langue.nomNatif]),
                    child: Container(
                      margin: const EdgeInsets.only(right: 6),
                      padding: const EdgeInsets.symmetric(
                          horizontal: 5, vertical: 1),
                      decoration: BoxDecoration(
                        border: Border.all(color: theme.colorScheme.outline),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(langue.badge,
                          style: discret?.copyWith(
                              fontSize: 10, fontWeight: FontWeight.w600)),
                    ),
                  ),
                if (post.local)
                  Icon(Icons.place_outlined,
                      size: 16, color: theme.colorScheme.primary),
                if (!post.relayable)
                  Padding(
                    padding: const EdgeInsets.only(left: 6),
                    child: Tooltip(
                      message: t('L\'auteur n\'autorise pas le relais'),
                      child: Icon(Icons.lock_outline,
                          size: 16, color: theme.colorScheme.onSurfaceVariant),
                    ),
                  ),
                if (post.enVitrine)
                  Padding(
                    padding: const EdgeInsets.only(left: 6),
                    child: Icon(Icons.star,
                        size: 16, color: Colors.amber.shade700),
                  ),
              ],
            ),
            if (!(post.deMoi && !estRelais))
              Text(ligneConfiance(post),
                  style: discret?.copyWith(
                      color: theme.colorScheme.primary,
                      fontWeight: FontWeight.w600)),
            if (post.deMoi && !estRelais)
              Text(tf('Pour : {0}', [post.audience]), style: discret),
            if (post.etat != null)
              Text(t(post.etat!),
                  style: discret?.copyWith(
                      color: theme.colorScheme.error,
                      fontWeight: FontWeight.w700)),
            if (post.refus > 0)
              Text(
                  tf('Pas accepté par {0} contact(s) : votre palier ou votre quota, vu de chez eux, ne le permet pas encore',
                      [post.refus]),
                  style: discret?.copyWith(color: theme.colorScheme.error)),
            if (post.genre != 'post') ...[
              const SizedBox(height: 8),
              Text(nomGenre(post.genre).toUpperCase(),
                  style: theme.textTheme.labelSmall?.copyWith(
                      color: theme.colorScheme.primary, letterSpacing: 1.2)),
            ],
            if (post.titre != null)
              Text(post.titre!, style: theme.textTheme.titleMedium),
            if (post.texte.isNotEmpty) ...[
              const SizedBox(height: 8),
              if (post.genre == 'article')
                TexteArticle(texte: post.texte)
              else
                Text(post.texte, style: theme.textTheme.bodyLarge),
            ],
            if (media != null) ...[
              const SizedBox(height: 10),
              ClipRRect(
                borderRadius: BorderRadius.circular(10),
                child: AspectRatio(
                  aspectRatio: media.largeur / media.hauteur,
                  // Image.memory animates GIFs automatically.
                  child: Image.memory(media.donnees,
                      fit: BoxFit.cover, gaplessPlayback: true),
                ),
              ),
            ],
            if (post.genre == 'discussion')
              FilDiscussion(post: post, aChange: aChange),
            if (post.genre == 'votation')
              BulletinVotation(post: post, aChange: aChange),
            if (expiration != null || post.modifie) ...[
              const SizedBox(height: 6),
              Text(
                  [
                    if (post.modifie) t('Modifié'),
                    if (expiration != null) expiration
                  ].join(' · '),
                  style: discret),
            ],
            Wrap(
              spacing: 4,
              children: [
                if (!post.deMoi)
                  TextButton.icon(
                    icon: const Icon(Icons.repeat, size: 18),
                    label: Text(t('Relayer')),
                    onPressed: post.peutRelayer
                        ? () => _agir(
                            context,
                            () => relayer(id: post.id, commentaire: '')
                                .then((_) {}),
                            t('Relayé vers vos contacts'))
                        : null,
                  ),
                if (post.deMoi && !estRelais)
                  TextButton.icon(
                    icon: Icon(post.enVitrine ? Icons.star : Icons.star_border,
                        size: 18),
                    label: Text(post.enVitrine
                        ? t('Retirer de la vitrine')
                        : t('Vitrine')),
                    onPressed: () => _agir(
                      context,
                      () => basculerVitrine(id: post.id).then((_) {}),
                      post.enVitrine
                          ? t('Retiré de la vitrine : il expirera')
                          : t('En vitrine : il n\'expirera pas'),
                    ),
                  ),
                if (!post.deMoi)
                  TextButton(
                    onPressed: () => _agir(
                        context,
                        () => masquerAuteur(id: post.id),
                        t('Masqué : ses posts ne s\'affichent plus')),
                    child: Text(t('Masquer')),
                  ),
                if (!post.deMoi)
                  TextButton(
                    onPressed: () => signalerPost(context, post, aChange),
                    child: Text(t('Signaler')),
                  ),
                if (post.deMoi && !estRelais) ...[
                  if (post.genre != 'votation')
                    TextButton(
                        onPressed: () => _modifier(context),
                        child: Text(t('Modifier'))),
                  TextButton(
                    onPressed: () => _agir(
                      context,
                      () => suspendre(id: post.id, oui: !post.suspendu),
                      post.suspendu
                          ? t('Réactivé')
                          : t('Suspendu : il disparaît chez les autres'),
                    ),
                    child:
                        Text(post.suspendu ? t('Réactiver') : t('Suspendre')),
                  ),
                ],
                if (post.deMoi)
                  TextButton(
                    onPressed: () => _agir(context,
                        () => supprimer(id: post.id), t('Supprimé, partout')),
                    child: Text(
                        estRelais ? t('Retirer mon relais') : t('Supprimer')),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
