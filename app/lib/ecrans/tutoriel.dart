import 'dart:io';

import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import '../i18n.dart';

/// A short welcome on first launch: what Tilo is, why it is safe, how to start.
/// Shown once (a small file remembers it), and again from Me → "See the introduction".

const _fichierTuto = 'tutoriel_vu.txt';

Future<File> _fichier() async =>
    File('${(await getApplicationDocumentsDirectory()).path}/$_fichierTuto');

Future<bool> tutorielVu() async {
  try {
    return await (await _fichier()).exists();
  } catch (_) {
    return true; // no documents folder: do not block the start
  }
}

Future<void> marquerTutorielVu() async {
  try {
    await (await _fichier()).writeAsString('1');
  } catch (_) {}
}

class _Page {
  const _Page(this.icone, this.titre, this.texte);
  final IconData? icone; // null: the linden logo
  final String titre;
  final String texte;
}

const _pages = [
  _Page(null, 'Bienvenue sur Tilo',
      'Le réseau social des gens que vous croisez vraiment : votre famille, vos voisins, les commerçants du coin.'),
  _Page(Icons.lock_outline, 'Vos données restent chez vous',
      'Pas de serveur central, pas de publicité, pas d\'algorithme. Ce que vous publiez reste sur votre téléphone et sur celui des personnes que vous choisissez.'),
  _Page(Icons.handshake_outlined, 'On s\'ajoute en vrai',
      'Pour ajouter quelqu\'un, retrouvez-vous : l\'un montre son code, l\'autre le scanne, et vous vérifiez que les mêmes 4 chiffres s\'affichent.'),
  _Page(Icons.eco_outlined, 'Léger et éphémère',
      'Vos posts s\'effacent après 7 jours, sauf ceux que vous gardez en vitrine. Vous choisissez qui les voit : famille, voisins, pro…'),
  _Page(Icons.qr_code_2, 'Les points Tilo',
      'Un QR code sur une affiche, un objet à vendre, un chat perdu : scannez-le pour voir et répondre, sans échanger vos numéros.'),
  _Page(Icons.shield_outlined, 'Une précaution',
      'Faites une sauvegarde (Moi → Sauvegarde) et notez votre phrase secrète sur papier : c\'est la seule façon de retrouver votre compte si vous perdez votre téléphone.'),
];

class Tutoriel extends StatefulWidget {
  const Tutoriel({super.key, required this.fini});

  /// Called when the person finishes or skips.
  final VoidCallback fini;

  @override
  State<Tutoriel> createState() => _TutorielState();
}

class _TutorielState extends State<Tutoriel> {
  final _controleur = PageController();
  int _page = 0;

  @override
  void dispose() {
    _controleur.dispose();
    super.dispose();
  }

  Future<void> _terminer() async {
    await marquerTutorielVu();
    widget.fini();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final derniere = _page == _pages.length - 1;
    return Scaffold(
      body: SafeArea(
        child: Column(children: [
          Align(
            alignment: Alignment.centerRight,
            child: TextButton(onPressed: _terminer, child: Text(t('Passer'))),
          ),
          Expanded(
            child: PageView.builder(
              controller: _controleur,
              itemCount: _pages.length,
              onPageChanged: (p) => setState(() => _page = p),
              itemBuilder: (context, i) {
                final p = _pages[i];
                return Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 32),
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      if (p.icone == null)
                        SvgPicture.asset('assets/logo.svg', height: 160)
                      else
                        CircleAvatar(
                          radius: 56,
                          backgroundColor: theme.colorScheme.primaryContainer,
                          child: Icon(p.icone,
                              size: 56,
                              color: theme.colorScheme.onPrimaryContainer),
                        ),
                      const SizedBox(height: 32),
                      Text(t(p.titre),
                          style: theme.textTheme.headlineSmall,
                          textAlign: TextAlign.center),
                      const SizedBox(height: 16),
                      Text(t(p.texte),
                          style: theme.textTheme.bodyLarge,
                          textAlign: TextAlign.center),
                    ],
                  ),
                );
              },
            ),
          ),
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              for (var i = 0; i < _pages.length; i++)
                AnimatedContainer(
                  duration: const Duration(milliseconds: 200),
                  margin: const EdgeInsets.all(4),
                  width: i == _page ? 20 : 8,
                  height: 8,
                  decoration: BoxDecoration(
                    color: i == _page
                        ? theme.colorScheme.primary
                        : theme.colorScheme.outlineVariant,
                    borderRadius: BorderRadius.circular(4),
                  ),
                ),
            ],
          ),
          Padding(
            padding: const EdgeInsets.all(24),
            child: SizedBox(
              width: double.infinity,
              child: FilledButton(
                onPressed: derniere
                    ? _terminer
                    : () => _controleur.nextPage(
                        duration: const Duration(milliseconds: 300),
                        curve: Curves.easeOut),
                child: Text(derniere ? t('Commencer') : t('Suivant')),
              ),
            ),
          ),
        ]),
      ),
    );
  }
}
