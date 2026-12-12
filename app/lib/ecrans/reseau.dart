import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import 'canaux.dart';
import 'contacts.dart';

/// The "Network" tab: contacts and invitation, public channels.
class Reseau extends StatelessWidget {
  const Reseau({super.key});

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: Text(t('Réseau')),
          bottom: TabBar(tabs: [
            Tab(text: t('Contacts')),
            Tab(text: t('Sujets')),
          ]),
        ),
        body: const TabBarView(children: [Contacts(), Canaux()]),
      ),
    );
  }
}
