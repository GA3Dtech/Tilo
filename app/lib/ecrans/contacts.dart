import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../src/rust/api/reseau.dart';

/// Votre invitation en QR code, et l'ajout de contacts en face à face.
class Contacts extends StatefulWidget {
  const Contacts({super.key});

  @override
  State<Contacts> createState() => _ContactsState();
}

class _ContactsState extends State<Contacts> {
  late Future<String> _invitation = monInvitation();
  List<ContactVue> _contacts = [];

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final liste = await contacts();
    if (mounted) setState(() => _contacts = liste);
  }

  Future<void> _ajouter(String invitation) async {
    try {
      final contact = await ajouterContact(invitation: invitation);
      await _charger();
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('${contact.nom} ajouté(e)')));
      }
    } catch (e) {
      if (mounted)
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('Invitation refusée : $e')));
    }
  }

  Future<void> _scanner() async {
    final code = await Navigator.of(context)
        .push<String>(MaterialPageRoute(builder: (_) => const _Scanner()));
    if (code != null) await _ajouter(code);
  }

  Future<void> _coller() async {
    final champ = TextEditingController();
    final code = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Coller une invitation'),
        content: TextField(
            controller: champ,
            maxLines: 4,
            decoration: const InputDecoration(hintText: 'inv1…')),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: const Text('Annuler')),
          FilledButton(
              onPressed: () => Navigator.pop(context, champ.text),
              child: const Text('Ajouter')),
        ],
      ),
    );
    if (code != null && code.trim().isNotEmpty) await _ajouter(code);
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Contacts')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text('Mon invitation',
              style: Theme.of(context).textTheme.titleMedium),
          const SizedBox(height: 4),
          const Text(
              'Faites scanner ce code par un proche que vous rencontrez.'),
          const SizedBox(height: 12),
          Center(
            child: FutureBuilder<String>(
              future: _invitation,
              builder: (context, etat) {
                if (etat.hasError) {
                  return TextButton(
                    onPressed: () =>
                        setState(() => _invitation = monInvitation()),
                    child: Text('Erreur : ${etat.error}\nRéessayer'),
                  );
                }
                if (!etat.hasData)
                  return const SizedBox(
                      height: 220,
                      child: Center(child: CircularProgressIndicator()));
                return Column(children: [
                  QrImageView(
                      data: etat.data!,
                      size: 240,
                      backgroundColor: Colors.white),
                  TextButton.icon(
                    icon: const Icon(Icons.copy),
                    label: const Text('Copier mon invitation'),
                    onPressed: () =>
                        Clipboard.setData(ClipboardData(text: etat.data!)),
                  ),
                ]);
              },
            ),
          ),
          const SizedBox(height: 16),
          Row(
            children: [
              Expanded(
                child: FilledButton.icon(
                  icon: const Icon(Icons.qr_code_scanner),
                  label: const Text('Scanner'),
                  onPressed: _scanner,
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: OutlinedButton.icon(
                  icon: const Icon(Icons.content_paste),
                  label: const Text('Coller'),
                  onPressed: _coller,
                ),
              ),
            ],
          ),
          const SizedBox(height: 24),
          Text('Mes contacts (${_contacts.length})',
              style: Theme.of(context).textTheme.titleMedium),
          for (final c in _contacts)
            ListTile(
              leading: CircleAvatar(
                  child: Text(c.nom.characters.first.toUpperCase())),
              title: Text(c.nom),
              subtitle: Text([
                if (c.distanceKm != null) 'à ${c.distanceKm!.round()} km',
                if (c.enPause) 'profil en pause',
              ].join(' · ')),
              trailing: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  DropdownButton<String?>(
                    value: c.groupe,
                    hint: const Text('Groupe'),
                    items: const [
                      DropdownMenuItem(value: null, child: Text('—')),
                      DropdownMenuItem(
                          value: 'Famille', child: Text('Famille')),
                      DropdownMenuItem(value: 'Pro', child: Text('Pro')),
                      DropdownMenuItem(
                          value: 'Voisins', child: Text('Voisins')),
                      DropdownMenuItem(
                          value: 'Connaissances', child: Text('Connaiss.')),
                    ],
                    onChanged: (g) async {
                      await classer(cle: c.cle, groupeNom: g, niveau: c.niveau);
                      _charger();
                    },
                  ),
                  const SizedBox(width: 6),
                  DropdownButton<int>(
                    value: c.niveau,
                    items: const [
                      DropdownMenuItem(value: 1, child: Text('1')),
                      DropdownMenuItem(value: 2, child: Text('2')),
                      DropdownMenuItem(value: 3, child: Text('3')),
                    ],
                    onChanged: (n) async {
                      await classer(
                          cle: c.cle, groupeNom: c.groupe, niveau: n ?? 3);
                      _charger();
                    },
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _Scanner extends StatefulWidget {
  const _Scanner();

  @override
  State<_Scanner> createState() => _ScannerState();
}

class _ScannerState extends State<_Scanner> {
  bool _trouve = false;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Scanner une invitation')),
      body: MobileScanner(
        onDetect: (capture) {
          final valeur = capture.barcodes.firstOrNull?.rawValue;
          if (!_trouve && valeur != null && valeur.startsWith('inv1')) {
            _trouve = true;
            Navigator.of(context).pop(valeur);
          }
        },
      ),
    );
  }
}
