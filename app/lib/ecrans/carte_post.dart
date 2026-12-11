import 'package:material_ui/material_ui.dart';

import '../src/rust/api/reseau.dart';

/// Un post du fil, avec sa chaîne de confiance et ses actions.
class CartePost extends StatelessWidget {
  const CartePost({super.key, required this.post, required this.aChange});

  final PostVue post;

  /// Appelé après une action (relais, vitrine, masquage) pour recharger le fil.
  final VoidCallback aChange;

  String _quand() {
    final date = DateTime.fromMillisecondsSinceEpoch(post.horodatageMs.toInt());
    final ecart = DateTime.now().difference(date);
    if (ecart.inMinutes < 1) return 'à l\'instant';
    if (ecart.inHours < 1) return 'il y a ${ecart.inMinutes} min';
    if (ecart.inDays < 1) return 'il y a ${ecart.inHours} h';
    return '${date.day}.${date.month}.${date.year}';
  }

  String? _expiration() {
    final ms = post.expireDansMs.toInt();
    if (ms < 0) return null;
    final jours = ms ~/ 86400000;
    if (jours >= 1) return 'expire dans $jours j';
    return 'expire dans ${ms ~/ 3600000} h';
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
        title: const Text('Modifier le post'),
        content: TextField(controller: champ, maxLines: 6, maxLength: 500),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: const Text('Annuler')),
          FilledButton(
              onPressed: () => Navigator.pop(context, champ.text),
              child: const Text('Enregistrer')),
        ],
      ),
    );
    if (texte != null && context.mounted) {
      await _agir(
          context,
          () => modifier(id: post.id, texte: texte).then((_) {}),
          'Modifié : la nouvelle version remplace l\'ancienne partout');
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
    return Card(
      margin: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (estRelais)
              Text('↻ Relayé par ${post.chaine.join(' → ')}', style: discret),
            if (post.commentaire != null)
              Text('« ${post.commentaire} »',
                  style: discret?.copyWith(fontStyle: FontStyle.italic)),
            Row(
              children: [
                Text(post.deMoi && !estRelais ? 'Vous' : post.auteur,
                    style: theme.textTheme.titleSmall),
                const SizedBox(width: 8),
                Text('· ${_quand()}', style: discret),
                const Spacer(),
                if (post.local)
                  Icon(Icons.place_outlined,
                      size: 16, color: theme.colorScheme.primary),
                if (!post.relayable)
                  Padding(
                    padding: const EdgeInsets.only(left: 6),
                    child: Tooltip(
                      message: 'L\'auteur n\'autorise pas le relais',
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
              Text(post.confiance,
                  style: discret?.copyWith(
                      color: theme.colorScheme.primary,
                      fontWeight: FontWeight.w600)),
            if (post.deMoi && !estRelais)
              Text('Pour : ${post.audience}', style: discret),
            if (post.etat != null)
              Text(post.etat!,
                  style: discret?.copyWith(
                      color: theme.colorScheme.error,
                      fontWeight: FontWeight.w700)),
            if (post.texte.isNotEmpty) ...[
              const SizedBox(height: 8),
              Text(post.texte, style: theme.textTheme.bodyLarge),
            ],
            if (media != null) ...[
              const SizedBox(height: 10),
              ClipRRect(
                borderRadius: BorderRadius.circular(10),
                child: AspectRatio(
                  aspectRatio: media.largeur / media.hauteur,
                  // Image.memory anime les GIF automatiquement.
                  child: Image.memory(media.donnees,
                      fit: BoxFit.cover, gaplessPlayback: true),
                ),
              ),
            ],
            if (expiration != null || post.modifie) ...[
              const SizedBox(height: 6),
              Text(
                  [
                    if (post.modifie) 'Modifié',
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
                    label: const Text('Relayer'),
                    onPressed: post.peutRelayer
                        ? () => _agir(
                            context,
                            () => relayer(id: post.id, commentaire: '')
                                .then((_) {}),
                            'Relayé vers vos contacts')
                        : null,
                  ),
                if (post.deMoi && !estRelais)
                  TextButton.icon(
                    icon: Icon(post.enVitrine ? Icons.star : Icons.star_border,
                        size: 18),
                    label: Text(
                        post.enVitrine ? 'Retirer de la vitrine' : 'Vitrine'),
                    onPressed: () => _agir(
                      context,
                      () => basculerVitrine(id: post.id).then((_) {}),
                      post.enVitrine
                          ? 'Retiré de la vitrine : il expirera'
                          : 'En vitrine : il n\'expirera pas',
                    ),
                  ),
                if (!post.deMoi)
                  TextButton(
                    onPressed: () => _agir(
                        context,
                        () => masquerAuteur(id: post.id),
                        'Masqué : ses posts ne s\'affichent plus'),
                    child: const Text('Masquer'),
                  ),
                if (post.deMoi && !estRelais) ...[
                  TextButton(
                      onPressed: () => _modifier(context),
                      child: const Text('Modifier')),
                  TextButton(
                    onPressed: () => _agir(
                      context,
                      () => suspendre(id: post.id, oui: !post.suspendu),
                      post.suspendu
                          ? 'Réactivé'
                          : 'Suspendu : il disparaît chez les autres',
                    ),
                    child: Text(post.suspendu ? 'Réactiver' : 'Suspendre'),
                  ),
                ],
                if (post.deMoi)
                  TextButton(
                    onPressed: () => _agir(context,
                        () => supprimer(id: post.id), 'Supprimé, partout'),
                    child: Text(estRelais ? 'Retirer mon relais' : 'Supprimer'),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
