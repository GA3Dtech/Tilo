import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import 'ecrans/navigation.dart';
import 'ecrans/creation_compte.dart';
import 'ecrans/tutoriel.dart';
import 'i18n.dart';
import 'theme.dart';
import 'src/rust/api/reseau.dart';
import 'src/rust/frb_generated.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  await initialiserLangue();
  await initialiserTheme();
  final dossier = (await getApplicationSupportDirectory()).path;
  runApp(Appli(dossier: dossier));
}

class Appli extends StatelessWidget {
  const Appli({super.key, required this.dossier});

  final String dossier;

  @override
  Widget build(BuildContext context) {
    // Rebuilt when the interface language changes. Material's own widgets keep
    // their default (English) localizations: no flutter_localizations, which has no gsw.
    return AnimatedBuilder(
      animation: Listenable.merge([langueUi, themeUi]),
      builder: (context, _) => MaterialApp(
        title: 'Tilo',
        debugShowCheckedModeBanner: false,
        themeMode: themeUi.value,
        // Linden green on lime plaster (design/IDENTITE.md); the street turns to evening in dark mode.
        theme: ThemeData(
          colorScheme: ColorScheme.fromSeed(
              seedColor: const Color(0xFF4F7A3A),
              surface: const Color(0xFFF8F5EC)),
          useMaterial3: true,
        ),
        darkTheme: ThemeData(
          colorScheme: ColorScheme.fromSeed(
              seedColor: const Color(0xFF4F7A3A), brightness: Brightness.dark),
          useMaterial3: true,
        ),
        home: Demarrage(dossier: dossier),
      ),
    );
  }
}

/// Opens the account if it exists, otherwise offers to create one.
class Demarrage extends StatefulWidget {
  const Demarrage({super.key, required this.dossier});

  final String dossier;

  @override
  State<Demarrage> createState() => _DemarrageState();
}

class _DemarrageState extends State<Demarrage> {
  late final Future<Profil?> _profil = demarrer(dossier: widget.dossier);
  late final Future<bool> _tutorielVu = tutorielVu();
  bool _tutorielFini = false;

  @override
  Widget build(BuildContext context) {
    return FutureBuilder<bool>(
      future: _tutorielVu,
      builder: (context, vu) {
        if (vu.connectionState != ConnectionState.done) {
          return const Scaffold(
              body: Center(child: CircularProgressIndicator()));
        }
        // First launch: a short welcome before anything else.
        if (vu.data == false && !_tutorielFini) {
          return Tutoriel(fini: () => setState(() => _tutorielFini = true));
        }
        return _compte();
      },
    );
  }

  Widget _compte() {
    return FutureBuilder<Profil?>(
      future: _profil,
      builder: (context, etat) {
        if (etat.connectionState != ConnectionState.done) {
          return const Scaffold(
              body: Center(child: CircularProgressIndicator()));
        }
        if (etat.hasError) {
          return Scaffold(
              body: Center(
                  child: Text(tf('Erreur au démarrage :\n{0}', [etat.error]))));
        }
        final profil = etat.data;
        if (profil == null) {
          return CreationCompte(dossier: widget.dossier);
        }
        return Racine(profil: profil);
      },
    );
  }
}
