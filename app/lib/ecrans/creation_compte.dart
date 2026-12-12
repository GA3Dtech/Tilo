import 'dart:async';

import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';
import 'package:geolocator/geolocator.dart';

import '../i18n.dart';
import '../theme.dart';
import '../src/rust/api/reseau.dart';
import 'navigation.dart';
import 'sauvegarde.dart';

/// Account creation: real name and location, reduced to a 5 km area on the Rust side.
class CreationCompte extends StatefulWidget {
  const CreationCompte({super.key, required this.dossier});

  final String dossier;

  @override
  State<CreationCompte> createState() => _CreationCompteState();
}

class _CreationCompteState extends State<CreationCompte> {
  final _nom = TextEditingController();
  bool _enCours = false;
  String? _erreur;

  @override
  void initState() {
    super.initState();
    langueUi.addListener(_langueChangee);
  }

  @override
  void dispose() {
    langueUi.removeListener(_langueChangee);
    _nom.dispose();
    super.dispose();
  }

  void _langueChangee() {
    if (mounted) setState(() {});
  }

  Future<void> _creer() async {
    setState(() {
      _enCours = true;
      _erreur = null;
    });
    try {
      final position = await _position();
      final profil = await creerCompte(
        dossier: widget.dossier,
        nom: _nom.text,
        latitude: position.latitude,
        longitude: position.longitude,
      );
      // The interface language chosen here becomes the account language.
      await definirLangue(code: langueUi.value.code);
      if (!mounted) return;
      Navigator.of(context).pushReplacement(
        MaterialPageRoute(builder: (_) => Racine(profil: profil)),
      );
    } catch (e) {
      setState(() => _erreur = '$e');
    } finally {
      if (mounted) setState(() => _enCours = false);
    }
  }

  /// Lost phone: recreate the account from a backup file and its passphrase.
  Future<void> _restaurer() async {
    final champ = TextEditingController(text: await cheminSauvegarde());
    if (!mounted) return;
    final chemin = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Restaurer une sauvegarde')),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(t(
                'Copiez d\'abord le fichier de sauvegarde sur ce téléphone, puis indiquez son chemin.')),
            TextField(
                controller: champ,
                maxLines: 3,
                decoration: InputDecoration(labelText: t('Fichier'))),
          ],
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, champ.text.trim()),
              child: Text(t('Continuer'))),
        ],
      ),
    );
    if (chemin == null || chemin.isEmpty || !mounted) return;
    final phrase = await demanderPhrase(context, confirmer: false);
    if (phrase == null || !mounted) return;
    setState(() {
      _enCours = true;
      _erreur = null;
    });
    try {
      final profil = await restaurerCompte(
          dossier: widget.dossier, chemin: chemin, phrase: phrase);
      await definirLangue(code: langueUi.value.code);
      if (!mounted) return;
      Navigator.of(context).pushReplacement(
        MaterialPageRoute(builder: (_) => Racine(profil: profil)),
      );
    } catch (e) {
      setState(() => _erreur = '$e');
    } finally {
      if (mounted) setState(() => _enCours = false);
    }
  }

  /// Approximate location: low accuracy is enough for a 5 km area.
  Future<Position> _position() async {
    if (!await Geolocator.isLocationServiceEnabled()) {
      throw t('Activez la localisation pour définir votre zone.');
    }
    var permission = await Geolocator.checkPermission();
    if (permission == LocationPermission.denied) {
      permission = await Geolocator.requestPermission();
    }
    if (permission == LocationPermission.denied ||
        permission == LocationPermission.deniedForever) {
      throw t('Sans localisation, impossible de définir votre zone.');
    }
    // Last known position if available: instant.
    final derniere = await Geolocator.getLastKnownPosition();
    if (derniere != null) return derniere;
    try {
      return await Geolocator.getCurrentPosition(
        locationSettings: const LocationSettings(
          accuracy: LocationAccuracy.low,
          timeLimit: Duration(seconds: 15),
        ),
      );
    } on TimeoutException {
      throw t(
          'Position introuvable. Réessayez à l\'extérieur ou vérifiez la localisation.');
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: ListView(
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  const BoutonTheme(),
                  DropdownButton<Langue>(
                    value: langueUi.value,
                    icon: const Icon(Icons.translate),
                    underline: const SizedBox(),
                    items: [
                      for (final l in Langue.values)
                        DropdownMenuItem(value: l, child: Text(l.nomNatif)),
                    ],
                    onChanged: (l) {
                      if (l != null) choisirLangue(l);
                    },
                  ),
                ],
              ),
              const SizedBox(height: 8),
              // The arcaded street with the linden at its head: where Tilo lives.
              ClipRRect(
                borderRadius: BorderRadius.circular(16),
                child: SizedBox(
                  height: 170,
                  child: SvgPicture.asset(
                      Theme.of(context).brightness == Brightness.dark
                          ? 'assets/rue/bandeau_soir.svg'
                          : 'assets/rue/bandeau_jour.svg',
                      fit: BoxFit.cover,
                      alignment: Alignment.centerLeft),
                ),
              ),
              const SizedBox(height: 20),
              Row(children: [
                SvgPicture.asset('assets/logo.svg', height: 44),
                const SizedBox(width: 10),
                Text(t('Bienvenue'),
                    style: Theme.of(context).textTheme.headlineMedium),
              ]),
              const SizedBox(height: 12),
              Text(
                t('Ici, chacun utilise son vrai nom. Votre position sert seulement à '
                    'calculer une zone d\'environ 5 km : la position exacte n\'est jamais '
                    'enregistrée ni partagée.'),
              ),
              const SizedBox(height: 32),
              TextField(
                controller: _nom,
                textCapitalization: TextCapitalization.words,
                decoration: InputDecoration(
                  labelText: t('Prénom et nom'),
                  border: const OutlineInputBorder(),
                ),
              ),
              const SizedBox(height: 24),
              FilledButton(
                onPressed: _enCours ? null : _creer,
                child: _enCours
                    ? const SizedBox(
                        height: 20,
                        width: 20,
                        child: CircularProgressIndicator(strokeWidth: 2))
                    : Text(t('Créer mon compte')),
              ),
              const SizedBox(height: 8),
              TextButton(
                onPressed: _enCours ? null : _restaurer,
                child: Text(
                    t('J\'ai perdu mon téléphone : restaurer une sauvegarde')),
              ),
              if (_erreur != null) ...[
                const SizedBox(height: 16),
                Text(_erreur!,
                    style:
                        TextStyle(color: Theme.of(context).colorScheme.error)),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
