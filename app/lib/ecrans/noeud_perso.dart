import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'scanner.dart';

/// Pairing with a personal node (Raspberry Pi, PC at home) that serves my posts and
/// collects my contacts' posts while my phone sleeps.
class NoeudPerso extends StatefulWidget {
  const NoeudPerso({super.key});

  @override
  State<NoeudPerso> createState() => _NoeudPersoState();
}

class _NoeudPersoState extends State<NoeudPerso> {
  String? _noeud;
  bool _charge = false;
  bool _enCours = false;

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final n = await noeudPerso();
    if (mounted) {
      setState(() {
        _noeud = n;
        _charge = true;
      });
    }
  }

  void _message(String texte) {
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(texte)));
  }

  Future<void> _appairer(String code) async {
    setState(() => _enCours = true);
    try {
      await appairerNoeudPerso(code: code.trim());
      _message(t('Nœud perso appairé.'));
    } catch (e) {
      _message(tf('Appairage impossible : {0}', [e]));
    } finally {
      if (mounted) setState(() => _enCours = false);
      await _charger();
    }
  }

  Future<void> _scanner() async {
    final code = await Navigator.of(context).push<String>(MaterialPageRoute(
        builder: (_) => ScannerCode(
            prefixes: const ['tilo-noeud1.'], titre: t('Scanner le code du nœud'))));
    if (code != null) await _appairer(code);
  }

  Future<void> _coller() async {
    final presse = await Clipboard.getData(Clipboard.kTextPlain);
    final champ = TextEditingController(text: presse?.text ?? '');
    if (!mounted) return;
    final code = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Coller le code du nœud')),
        content: TextField(
            controller: champ,
            maxLines: 4,
            decoration: const InputDecoration(hintText: 'tilo-noeud1.…')),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, champ.text),
              child: Text(t('Appairer'))),
        ],
      ),
    );
    if (code != null && code.trim().isNotEmpty) await _appairer(code);
  }

  Future<void> _oublier() async {
    await oublierNoeudPerso();
    await _charger();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(t('Nœud perso'))),
      body: !_charge
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              padding: const EdgeInsets.all(16),
              children: [
                Text(t(
                    'Un petit ordinateur toujours allumé chez vous (Raspberry Pi, vieux PC) '
                    'qui sert vos publications et récupère celles de vos proches pendant que '
                    'votre téléphone dort. Il porte votre identité : ne l\'appairez que chez vous.')),
                const SizedBox(height: 16),
                if (_noeud != null) ...[
                  ListTile(
                    leading: const Icon(Icons.dns_outlined),
                    title: Text(t('Nœud perso actif')),
                    subtitle: Text(_noeud!),
                  ),
                  OutlinedButton.icon(
                    icon: const Icon(Icons.link_off),
                    label: Text(t('Ne plus utiliser ce nœud')),
                    onPressed: _oublier,
                  ),
                ] else ...[
                  Text(t(
                      'Sur le nœud, lancez « noeud --dossier ~/tilo appairer », puis scannez le code affiché.')),
                  const SizedBox(height: 16),
                  if (_enCours)
                    const Center(child: CircularProgressIndicator())
                  else
                    Row(children: [
                      Expanded(
                        child: FilledButton.icon(
                          icon: const Icon(Icons.qr_code_scanner),
                          label: Text(t('Scanner')),
                          onPressed: _scanner,
                        ),
                      ),
                      const SizedBox(width: 12),
                      Expanded(
                        child: OutlinedButton.icon(
                          icon: const Icon(Icons.content_paste),
                          label: Text(t('Coller')),
                          onPressed: _coller,
                        ),
                      ),
                    ]),
                ],
              ],
            ),
    );
  }
}
