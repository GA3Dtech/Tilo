import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'accueil.dart';
import 'messages.dart';
import 'moi.dart';
import 'reseau.dart';

/// Root of the app once the account exists: a bottom bar with the feed,
/// direct messages, the network (contacts, topics, main street) and "Me".
class Racine extends StatefulWidget {
  const Racine({super.key, required this.profil});

  final Profil profil;

  @override
  State<Racine> createState() => _RacineState();
}

class _RacineState extends State<Racine> {
  int _onglet = 0;
  int _nonLus = 0;
  Timer? _minuteur;

  @override
  void initState() {
    super.initState();
    langueUi.addListener(_rafraichir);
    _compterNonLus();
    _minuteur =
        Timer.periodic(const Duration(seconds: 15), (_) => _compterNonLus());
  }

  @override
  void dispose() {
    _minuteur?.cancel();
    langueUi.removeListener(_rafraichir);
    super.dispose();
  }

  void _rafraichir() {
    if (mounted) setState(() {});
  }

  Future<void> _compterNonLus() async {
    try {
      final liste = await conversations();
      final total = liste.fold<int>(0, (s, c) => s + c.nonLus);
      if (mounted && total != _nonLus) setState(() => _nonLus = total);
    } catch (_) {
      // Node not ready yet: try again at the next tick.
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      // IndexedStack keeps each tab's state (scroll position, drafts).
      body: IndexedStack(
        index: _onglet,
        children: [
          Accueil(profil: widget.profil),
          Messages(lus: _compterNonLus),
          const Reseau(),
          Moi(profil: widget.profil),
        ],
      ),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _onglet,
        onDestinationSelected: (i) {
          setState(() => _onglet = i);
          _compterNonLus();
        },
        destinations: [
          NavigationDestination(
              icon: const Icon(Icons.dynamic_feed_outlined),
              selectedIcon: const Icon(Icons.dynamic_feed),
              label: t('Fil')),
          NavigationDestination(
              icon: Badge(
                  isLabelVisible: _nonLus > 0,
                  label: Text('$_nonLus'),
                  child: const Icon(Icons.chat_bubble_outline)),
              selectedIcon: Badge(
                  isLabelVisible: _nonLus > 0,
                  label: Text('$_nonLus'),
                  child: const Icon(Icons.chat_bubble)),
              label: t('Messages')),
          NavigationDestination(
              icon: const Icon(Icons.people_outline),
              selectedIcon: const Icon(Icons.people),
              label: t('Réseau')),
          NavigationDestination(
              icon: const Icon(Icons.person_outline),
              selectedIcon: const Icon(Icons.person),
              label: t('Moi')),
        ],
      ),
    );
  }
}
