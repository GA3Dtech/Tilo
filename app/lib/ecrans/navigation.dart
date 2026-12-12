import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../mise_a_jour.dart';
import '../i18n.dart';
import '../liens.dart';
import '../src/rust/api/points.dart' as pts;
import '../src/rust/api/reseau.dart';
import 'accueil.dart';
import 'messages.dart';
import 'moi.dart';
import 'points.dart';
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
    ecouterLiens();
    lienRecu.addListener(_lienRecu);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _premierLien();
      verifierAuDemarrage(context);
    });
  }

  /// A point link arrived while the app was open.
  void _lienRecu() {
    final lien = lienRecu.value;
    if (lien != null && mounted && pts.estUnPoint(texte: lien)) {
      ouvrirCodePoint(context, lien, accueil: true);
    }
  }

  /// The app was opened from a point (App Link): land on it, already following it.
  /// Otherwise, on a fresh account, offer once to read a code copied from the web viewer
  /// (no install referrer: design decision 7).
  Future<void> _premierLien() async {
    final lien = await lienInitial();
    if (!mounted) return;
    if (lien != null && pts.estUnPoint(texte: lien)) {
      await ouvrirCodePoint(context, lien, accueil: true);
      return;
    }
    try {
      final neuf = (await contacts()).isEmpty && (await pts.points()).isEmpty;
      if (!neuf || !await pts.premiereFois(quoi: 'presse_papier')) return;
      if (await Clipboard.hasStrings() != true || !mounted) return;
      final lire = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(t("Venez-vous d'une affiche ?")),
          content: Text(t(
              "Si vous avez copié le code d'un point Tilo sur sa page web, Tilo peut lire le presse-papiers une seule fois pour l'ouvrir. Sinon, scannez l'affiche à nouveau.")),
          actions: [
            TextButton(
                onPressed: () => Navigator.pop(context, false),
                child: Text(t('Non merci'))),
            FilledButton(
                onPressed: () => Navigator.pop(context, true),
                child: Text(t('Lire le presse-papiers'))),
          ],
        ),
      );
      if (lire != true) return;
      final texte = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
      if (texte != null && pts.estUnPoint(texte: texte) && mounted) {
        await ouvrirCodePoint(context, texte, accueil: true);
      }
    } catch (_) {
      // Node not ready: no offer this time.
    }
  }

  @override
  void dispose() {
    _minuteur?.cancel();
    langueUi.removeListener(_rafraichir);
    lienRecu.removeListener(_lienRecu);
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
