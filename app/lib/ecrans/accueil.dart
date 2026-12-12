import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'carte_post.dart';
import 'contacts.dart';
import 'noeud_perso.dart';
import 'rediger.dart';

/// News feed: your contacts' posts and your own, newest first.
class Accueil extends StatefulWidget {
  const Accueil({super.key, required this.profil});

  final Profil profil;

  @override
  State<Accueil> createState() => _AccueilState();
}

class _AccueilState extends State<Accueil> {
  List<PostVue> _posts = [];
  bool _pause = false;

  /// Feed language filter (codes); empty = all languages.
  List<String> _filtre = [];
  Timer? _rafraichissement;

  @override
  void initState() {
    super.initState();
    langueUi.addListener(_langueChangee);
    _charger();
    // The node syncs by itself every 30 s; we just re-read the local database.
    _rafraichissement =
        Timer.periodic(const Duration(seconds: 15), (_) => _charger());
  }

  @override
  void dispose() {
    _rafraichissement?.cancel();
    langueUi.removeListener(_langueChangee);
    super.dispose();
  }

  void _langueChangee() {
    if (mounted) setState(() {});
  }

  Future<void> _charger() async {
    final posts = await fil(limite: 100);
    final pause = await enPause();
    final filtre = await filtreLangues();
    if (mounted) {
      setState(() {
        _posts = posts;
        _pause = pause;
        _filtre = filtre;
      });
    }
  }

  Future<void> _basculerPause(bool actif) async {
    await mettreEnPause(oui: !actif);
    await _charger();
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
        content: Text(actif
            ? t('Profil réactivé : vos posts réapparaissent')
            : t('Profil en pause : personne ne voit plus vos posts')),
      ));
    }
  }

  Future<void> _synchroniser() async {
    try {
      final nouveaux = await synchroniser();
      await _charger();
      if (mounted && nouveaux > 0) {
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(tf('{0} nouveau(x) post(s)', [nouveaux]))));
      }
    } catch (e) {
      if (mounted)
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(tf('Synchro : {0}', [e]))));
    }
  }

  /// Dialog to choose the feed languages; "all languages" clears the filter.
  Future<void> _choisirFiltre() async {
    // Working copy: an empty set means all languages.
    var choix = {..._filtre};
    final valide = await showDialog<bool>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, majDialogue) {
          bool coche(Langue l) => choix.isEmpty || choix.contains(l.code);
          return AlertDialog(
            title: Text(t('Filtrer par langue')),
            content: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  CheckboxListTile(
                    title: Text(t('Toutes les langues')),
                    value: choix.isEmpty,
                    onChanged: (_) => majDialogue(() => choix = {}),
                  ),
                  const Divider(),
                  for (final l in Langue.values)
                    CheckboxListTile(
                      title: Text(l.nomNatif),
                      secondary: Text(l.badge),
                      value: coche(l),
                      onChanged: (oui) => majDialogue(() {
                        if (choix.isEmpty) {
                          choix = {for (final x in Langue.values) x.code};
                        }
                        if (oui == true) {
                          choix.add(l.code);
                        } else if (choix.length > 1) {
                          choix.remove(l.code);
                        }
                        if (choix.length == Langue.values.length) choix = {};
                      }),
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
                  child: Text(t('Appliquer'))),
            ],
          );
        },
      ),
    );
    if (valide != true) return;
    await definirFiltreLangues(codes: choix.toList());
    await _charger();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.profil.nom),
        actions: [
          Tooltip(
            message: _pause ? t('Profil en pause') : t('Profil actif'),
            child: Switch(value: !_pause, onChanged: _basculerPause),
          ),
          IconButton(
            tooltip: t('Filtrer par langue'),
            icon: Icon(
                _filtre.isEmpty ? Icons.filter_alt_outlined : Icons.filter_alt),
            onPressed: _choisirFiltre,
          ),
          const BoutonLangue(),
          IconButton(
            tooltip: t('Contacts et invitation'),
            icon: const Icon(Icons.people_outline),
            onPressed: () => Navigator.of(context)
                .push(MaterialPageRoute(builder: (_) => const Contacts())),
          ),
          PopupMenuButton<String>(
            onSelected: (choix) {
              if (choix == 'noeud') {
                Navigator.of(context).push(
                    MaterialPageRoute(builder: (_) => const NoeudPerso()));
              }
            },
            itemBuilder: (_) => [
              PopupMenuItem(value: 'noeud', child: Text(t('Nœud perso'))),
            ],
          ),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: _synchroniser,
        child: _posts.isEmpty
            ? ListView(children: [
                Padding(
                  padding: const EdgeInsets.all(32),
                  child: Text(
                    _filtre.isEmpty
                        ? t('Rien pour l\'instant. Ajoutez des proches depuis l\'icône Contacts, '
                            'puis tirez vers le bas pour synchroniser.')
                        : t('Aucune publication dans les langues choisies.'),
                    textAlign: TextAlign.center,
                  ),
                ),
              ])
            : ListView.builder(
                itemCount: _posts.length,
                itemBuilder: (_, i) =>
                    CartePost(post: _posts[i], aChange: _charger),
              ),
      ),
      floatingActionButton: FloatingActionButton.extended(
        icon: const Icon(Icons.edit_outlined),
        label: Text(t('Publier')),
        onPressed: () async {
          final publie = await Navigator.of(context)
              .push<bool>(MaterialPageRoute(builder: (_) => const Rediger()));
          if (publie == true) _charger();
        },
      ),
    );
  }
}
