import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:geolocator/geolocator.dart';

import '../src/rust/api/reseau.dart';
import 'accueil.dart';

/// Création du compte : vrai nom et position, réduite à une zone de 5 km côté Rust.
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
      if (!mounted) return;
      Navigator.of(context).pushReplacement(
        MaterialPageRoute(builder: (_) => Accueil(profil: profil)),
      );
    } catch (e) {
      setState(() => _erreur = '$e');
    } finally {
      if (mounted) setState(() => _enCours = false);
    }
  }

  /// Position approximative : une précision basse suffit pour une zone de 5 km.
  Future<Position> _position() async {
    if (!await Geolocator.isLocationServiceEnabled()) {
      throw 'Activez la localisation pour définir votre zone.';
    }
    var permission = await Geolocator.checkPermission();
    if (permission == LocationPermission.denied) {
      permission = await Geolocator.requestPermission();
    }
    if (permission == LocationPermission.denied ||
        permission == LocationPermission.deniedForever) {
      throw 'Sans localisation, impossible de définir votre zone.';
    }
    // Dernière position connue si elle existe : instantané.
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
      throw 'Position introuvable. Réessayez à l\'extérieur ou vérifiez la localisation.';
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              const SizedBox(height: 40),
              Text('Bienvenue',
                  style: Theme.of(context).textTheme.headlineMedium),
              const SizedBox(height: 12),
              const Text(
                'Ici, chacun utilise son vrai nom. Votre position sert seulement à '
                'calculer une zone d\'environ 5 km : la position exacte n\'est jamais '
                'enregistrée ni partagée.',
              ),
              const SizedBox(height: 32),
              TextField(
                controller: _nom,
                textCapitalization: TextCapitalization.words,
                decoration: const InputDecoration(
                  labelText: 'Prénom et nom',
                  border: OutlineInputBorder(),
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
                    : const Text('Créer mon compte'),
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
