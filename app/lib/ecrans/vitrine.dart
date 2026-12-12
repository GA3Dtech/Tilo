import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'carte_post.dart';
import 'messages.dart';
import 'rue_dessin.dart';

/// The main street: the showcases of my contacts and neighbours.
class RueCentrale extends StatefulWidget {
  const RueCentrale({super.key});

  @override
  State<RueCentrale> createState() => _RueCentraleState();
}

class _RueCentraleState extends State<RueCentrale> {
  List<VitrineVue> _rue = [];

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final rue = await rueCentrale();
    if (mounted) setState(() => _rue = rue);
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    return RefreshIndicator(
      onRefresh: _charger,
      child: ListView(
        padding: const EdgeInsets.symmetric(vertical: 8),
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 4, 16, 8),
            child: Text(
                t('Les vitrines de vos contacts et, si vous suivez « Autour de moi », des voisins. Touchez un nom pour entrer.'),
                style: discret),
          ),
          // A walk under the arcades: the linden at the head of the street, then one
          // house per person, their showcase in the shop window.
          LayoutBuilder(builder: (context, contraintes) {
            final hauteur = (contraintes.maxWidth * 1.05).clamp(340.0, 460.0);
            return Column(children: [
              Ciel(
                  child: SizedBox(
                height: hauteur,
                child: ListView(
                  scrollDirection: Axis.horizontal,
                  children: [
                    TeteDeRue(hauteur: hauteur),
                    for (final v in _rue)
                      Maison(
                        cle: v.cle,
                        nom: v.nom,
                        hauteur: hauteur,
                        onTap: () => ouvrirPersonne(context, v.cle),
                        vitrine: _Devanture(vitrine: v),
                      ),
                  ],
                ),
              )),
              const Pave(),
            ]);
          }),
          if (_rue.isEmpty)
            Padding(
              padding: const EdgeInsets.all(32),
              child: Text(
                  t('La rue est encore vide : aucune vitrine chez vos contacts ou voisins.'),
                  textAlign: TextAlign.center),
            )
          else
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
              child: Text(t('Glissez pour remonter la rue.'),
                  style: discret, textAlign: TextAlign.center),
            ),
        ],
      ),
    );
  }
}

/// The content of a shop window: what the person keeps on show.
class _Devanture extends StatelessWidget {
  const _Devanture({required this.vitrine});

  final VitrineVue vitrine;

  @override
  Widget build(BuildContext context) {
    const encre = Color(0xFF3B2D22);
    final p = vitrine.posts.isEmpty ? null : vitrine.posts.first;
    return Padding(
      padding: const EdgeInsets.all(4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(
            child: Text(
              p == null ? '' : (p.titre ?? p.texte),
              maxLines: 4,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                  fontSize: 11,
                  height: 1.25,
                  color: encre,
                  fontWeight: p?.titre != null ? FontWeight.w700 : null),
            ),
          ),
          Text(
            [
              vitrine.contact ? t('contact') : t('voisin·e'),
              tf('{0} en vitrine', [vitrine.posts.length]),
            ].join(' · '),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontSize: 9, color: Color(0xFF6B4A33)),
          ),
        ],
      ),
    );
  }
}

/// Opens a person's page (`cle`: full key; `null` for mine).
Future<void> ouvrirPersonne(BuildContext context, String? cle) =>
    Navigator.of(context)
        .push(MaterialPageRoute(builder: (_) => PagePersonne(cle: cle)));

/// A person's page: their showcase, then their current posts.
class PagePersonne extends StatefulWidget {
  const PagePersonne({super.key, this.cle});

  /// Full key (hex); `null` for my own page.
  final String? cle;

  @override
  State<PagePersonne> createState() => _PagePersonneState();
}

class _PagePersonneState extends State<PagePersonne> {
  PersonneVue? _page;
  Object? _erreur;

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    try {
      final page = await pagePersonne(cle: widget.cle);
      if (mounted) setState(() => _page = page);
    } catch (e) {
      if (mounted) setState(() => _erreur = e);
    }
  }

  @override
  Widget build(BuildContext context) {
    final page = _page;
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    return Scaffold(
      appBar: AppBar(
        title:
            Text(page == null ? '' : (page.moi ? t('Ma vitrine') : page.nom)),
        actions: [
          if (page != null && page.contact)
            IconButton(
              tooltip: t('Écrire'),
              icon: const Icon(Icons.chat_bubble_outline),
              onPressed: () => Navigator.of(context).push(MaterialPageRoute(
                  builder: (_) =>
                      EcranConversation(cle: page.cle, nom: page.nom))),
            ),
        ],
      ),
      body: page == null
          ? Center(
              child: _erreur == null
                  ? const CircularProgressIndicator()
                  : Text('$_erreur'))
          : RefreshIndicator(
              onRefresh: _charger,
              child: ListView(
                padding: const EdgeInsets.only(bottom: 16),
                children: [
                  InterieurBoutique(nom: page.nom),
                  ListTile(
                    leading: CircleAvatar(
                        child: Text(page.nom.characters.first.toUpperCase())),
                    title: Text(page.nom, style: theme.textTheme.titleMedium),
                    subtitle: Text([
                      if (page.moi) t('Vous'),
                      if (!page.moi)
                        page.contact ? t('contact') : t('voisin·e'),
                      if (page.distanceKm != null)
                        tf('à {0} km', [page.distanceKm!.round()]),
                    ].join(' · ')),
                  ),
                  _Titre(texte: t('Vitrine')),
                  if (page.vitrine.isEmpty)
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      child: Text(
                          page.moi
                              ? t('Votre vitrine est vide : touchez « Vitrine » sous un de vos posts pour le garder en avant.')
                              : t('Rien en vitrine pour l\'instant.'),
                          style: discret),
                    ),
                  for (final p in page.vitrine)
                    CartePost(post: p, aChange: _charger),
                  _Titre(texte: t('Posts du moment')),
                  if (page.posts.isEmpty)
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      child: Text(t('Aucun post en cours.'), style: discret),
                    ),
                  for (final p in page.posts)
                    CartePost(post: p, aChange: _charger),
                ],
              ),
            ),
    );
  }
}

class _Titre extends StatelessWidget {
  const _Titre({required this.texte});

  final String texte;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(16, 16, 16, 4),
        child: Text(texte, style: Theme.of(context).textTheme.titleMedium),
      );
}
