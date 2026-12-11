import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../src/rust/api/reseau.dart';
import 'carte_post.dart';
import 'contacts.dart';
import 'rediger.dart';

/// Fil d'actualité : les posts de vos contacts et les vôtres, du plus récent au plus ancien.
class Accueil extends StatefulWidget {
  const Accueil({super.key, required this.profil});

  final Profil profil;

  @override
  State<Accueil> createState() => _AccueilState();
}

class _AccueilState extends State<Accueil> {
  List<PostVue> _posts = [];
  bool _pause = false;
  Timer? _rafraichissement;

  @override
  void initState() {
    super.initState();
    _charger();
    // Le nœud synchronise tout seul toutes les 30 s ; on relit simplement la base locale.
    _rafraichissement =
        Timer.periodic(const Duration(seconds: 15), (_) => _charger());
  }

  @override
  void dispose() {
    _rafraichissement?.cancel();
    super.dispose();
  }

  Future<void> _charger() async {
    final posts = await fil(limite: 100);
    final pause = await enPause();
    if (mounted) {
      setState(() {
        _posts = posts;
        _pause = pause;
      });
    }
  }

  Future<void> _basculerPause(bool actif) async {
    await mettreEnPause(oui: !actif);
    await _charger();
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
        content: Text(actif
            ? 'Profil réactivé : vos posts réapparaissent'
            : 'Profil en pause : personne ne voit plus vos posts'),
      ));
    }
  }

  Future<void> _synchroniser() async {
    try {
      final nouveaux = await synchroniser();
      await _charger();
      if (mounted && nouveaux > 0) {
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text('$nouveaux nouveau(x) post(s)')));
      }
    } catch (e) {
      if (mounted)
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('Synchro : $e')));
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.profil.nom),
        actions: [
          Tooltip(
            message: _pause ? 'Profil en pause' : 'Profil actif',
            child: Switch(value: !_pause, onChanged: _basculerPause),
          ),
          IconButton(
            tooltip: 'Contacts et invitation',
            icon: const Icon(Icons.people_outline),
            onPressed: () => Navigator.of(context)
                .push(MaterialPageRoute(builder: (_) => const Contacts())),
          ),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: _synchroniser,
        child: _posts.isEmpty
            ? ListView(children: const [
                Padding(
                  padding: EdgeInsets.all(32),
                  child: Text(
                    'Rien pour l\'instant. Ajoutez des proches depuis l\'icône Contacts, '
                    'puis tirez vers le bas pour synchroniser.',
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
        label: const Text('Publier'),
        onPressed: () async {
          final publie = await Navigator.of(context)
              .push<bool>(MaterialPageRoute(builder: (_) => const Rediger()));
          if (publie == true) _charger();
        },
      ),
    );
  }
}
