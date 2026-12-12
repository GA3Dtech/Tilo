import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import 'contacts.dart';

/// The "Network" tab: contacts and invitation.
class Reseau extends StatelessWidget {
  const Reseau({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(t('Contacts'))),
      body: const Contacts(),
    );
  }
}
