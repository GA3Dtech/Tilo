import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';

/// Sync journal, for testers: what each sync round did, per contact and device.
/// The lines are diagnostic text in English (copied into bug reports as is).
class Journal extends StatefulWidget {
  const Journal({super.key});

  @override
  State<Journal> createState() => _JournalState();
}

class _JournalState extends State<Journal> {
  List<EntreeJournalVue> _lignes = [];
  bool _enCours = false;

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final lignes = await journalSynchro();
    if (mounted) setState(() => _lignes = lignes);
  }

  Future<void> _synchroniser() async {
    setState(() => _enCours = true);
    try {
      await synchroniser();
    } catch (_) {
      // The error is in the journal.
    } finally {
      if (mounted) setState(() => _enCours = false);
      await _charger();
    }
  }

  String _heure(EntreeJournalVue e) {
    final d = DateTime.fromMillisecondsSinceEpoch(e.horodatage.toInt());
    String deux(int n) => n.toString().padLeft(2, '0');
    return '${deux(d.hour)}:${deux(d.minute)}:${deux(d.second)}';
  }

  void _copier() {
    final texte = _lignes
        .map((e) => '${_heure(e)} ${e.ok ? 'ok ' : 'ERR'} ${e.texte}')
        .join('\n');
    Clipboard.setData(ClipboardData(text: texte));
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(t('Journal copié.'))));
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(t('Journal de synchro')),
        actions: [
          IconButton(
              tooltip: t('Copier'),
              icon: const Icon(Icons.copy),
              onPressed: _lignes.isEmpty ? null : _copier),
          IconButton(
              tooltip: t('Synchroniser maintenant'),
              icon: _enCours
                  ? const SizedBox(
                      width: 20,
                      height: 20,
                      child: CircularProgressIndicator(strokeWidth: 2))
                  : const Icon(Icons.sync),
              onPressed: _enCours ? null : _synchroniser),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: _charger,
        child: _lignes.isEmpty
            ? ListView(children: [
                Padding(
                  padding: const EdgeInsets.all(32),
                  child: Text(t('Aucune synchro pour l\'instant.'),
                      textAlign: TextAlign.center),
                )
              ])
            : ListView.builder(
                itemCount: _lignes.length,
                itemBuilder: (_, i) {
                  final e = _lignes[i];
                  return ListTile(
                    dense: true,
                    leading: Icon(e.ok ? Icons.check_circle_outline : Icons.error_outline,
                        color: e.ok ? Colors.green : Colors.red),
                    title: Text(e.texte),
                    subtitle: Text(_heure(e)),
                  );
                },
              ),
      ),
    );
  }
}
