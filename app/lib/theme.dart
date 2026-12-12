import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import 'i18n.dart';

/// Light, dark or following the phone. In dark mode the drawn street turns to evening.
final ValueNotifier<ThemeMode> themeUi = ValueNotifier(ThemeMode.system);

const _fichierTheme = 'theme_interface.txt';

Future<File> _fichier() async =>
    File('${(await getApplicationDocumentsDirectory()).path}/$_fichierTheme');

/// Loads the saved appearance (system by default). Works before the account exists.
Future<void> initialiserTheme() async {
  try {
    final f = await _fichier();
    if (await f.exists()) {
      final nom = (await f.readAsString()).trim();
      themeUi.value = ThemeMode.values
          .firstWhere((m) => m.name == nom, orElse: () => ThemeMode.system);
    }
  } catch (_) {
    // Unreadable: follow the phone.
  }
}

/// Changes the appearance and saves it.
Future<void> choisirTheme(ThemeMode mode) async {
  themeUi.value = mode;
  try {
    await (await _fichier()).writeAsString(mode.name);
  } catch (_) {
    // Not saved: the choice still applies for this session.
  }
}

String nomTheme(ThemeMode mode) => switch (mode) {
      ThemeMode.system => t('Comme le téléphone'),
      ThemeMode.light => t('Clair'),
      ThemeMode.dark => t('Sombre'),
    };

IconData iconeTheme(ThemeMode mode) => switch (mode) {
      ThemeMode.system => Icons.brightness_auto_outlined,
      ThemeMode.light => Icons.light_mode_outlined,
      ThemeMode.dark => Icons.dark_mode_outlined,
    };

/// Menu to choose light, dark or system.
class BoutonTheme extends StatelessWidget {
  const BoutonTheme({super.key});

  @override
  Widget build(BuildContext context) {
    return PopupMenuButton<ThemeMode>(
      tooltip: t('Apparence'),
      icon: Icon(iconeTheme(themeUi.value)),
      initialValue: themeUi.value,
      onSelected: choisirTheme,
      itemBuilder: (_) => [
        for (final m in ThemeMode.values)
          CheckedPopupMenuItem(
              value: m, checked: m == themeUi.value, child: Text(nomTheme(m))),
      ],
    );
  }
}
