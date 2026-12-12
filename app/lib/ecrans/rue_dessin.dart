import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';

/// The drawn main street: one narrow arcaded house per person, their name painted on the
/// fascia and their showcase in the shop window (Bern, Murten, Thun, Aarberg).
///
/// The drawings come from design/outils/generer.py; these constants mirror MAISON_L,
/// MAISON_H, ENSEIGNE and VITRINE there. Keep them in sync.
const double maisonL = 300;
const double maisonH = 560;
const Rect _enseigne = Rect.fromLTWH(34, 387, 232, 22);
const Rect _vitrine = Rect.fromLTWH(58, 452, 184, 96);
const int _nbMaisons = 6;

bool _soir(BuildContext context) =>
    Theme.of(context).brightness == Brightness.dark;

/// Always the same house for the same person.
int varianteMaison(String cle) =>
    cle.codeUnits.fold<int>(0, (a, c) => (a * 31 + c) & 0x3fffffff) %
    _nbMaisons;

Rect _echelle(Rect r, double s) =>
    Rect.fromLTWH(r.left * s, r.top * s, r.width * s, r.height * s);

class Maison extends StatelessWidget {
  const Maison({
    super.key,
    required this.cle,
    required this.nom,
    required this.hauteur,
    required this.vitrine,
    this.onTap,
  });

  final String cle;
  final String nom;
  final double hauteur;

  /// What is shown in the shop window.
  final Widget vitrine;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final s = hauteur / maisonH;
    final moment = _soir(context) ? 'soir' : 'jour';
    return Semantics(
      button: true,
      label: nom,
      child: GestureDetector(
        onTap: onTap,
        child: SizedBox(
          width: maisonL * s,
          height: hauteur,
          child: Stack(children: [
            Positioned.fill(
                child: SvgPicture.asset(
                    'assets/rue/maison_${varianteMaison(cle)}_$moment.svg')),
            Positioned.fromRect(
              rect: _echelle(_enseigne, s),
              child: Center(
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 6),
                    child: Text(nom,
                        maxLines: 1,
                        style: const TextStyle(
                            fontFamily: 'serif',
                            fontWeight: FontWeight.w700,
                            color: Color(0xFFF1E3B0),
                            letterSpacing: .5)),
                  ),
                ),
              ),
            ),
            Positioned.fromRect(
                rect: _echelle(_vitrine, s).deflate(3), child: vitrine),
          ]),
        ),
      ),
    );
  }
}

/// The head of the street: the linden tree, cut from the street banner.
class TeteDeRue extends StatelessWidget {
  const TeteDeRue({super.key, required this.hauteur});

  final double hauteur;

  @override
  Widget build(BuildContext context) {
    // The banner is 2260 × 760; its street level (top of the pavement) sits at 640.
    final s = hauteur / 640;
    return ClipRect(
      child: SizedBox(
        width: 470 * s,
        height: hauteur,
        child: OverflowBox(
          alignment: Alignment.topLeft,
          maxWidth: 2260 * s,
          maxHeight: 760 * s,
          child: SvgPicture.asset(
              'assets/rue/bandeau_${_soir(context) ? 'soir' : 'jour'}.svg',
              width: 2260 * s,
              height: 760 * s),
        ),
      ),
    );
  }
}

/// The sky behind the roofs.
class Ciel extends StatelessWidget {
  const Ciel({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => DecoratedBox(
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: _soir(context)
                ? const [
                    Color(0xFF1D2740),
                    Color(0xFF5B4A63),
                    Color(0xFFC98B5E)
                  ]
                : const [Color(0xFFCFE0E8), Color(0xFFF4F1E8)],
          ),
        ),
        child: child,
      );
}

/// Pavement under the houses.
class Pave extends StatelessWidget {
  const Pave({super.key});

  @override
  Widget build(BuildContext context) => Container(
        height: 14,
        color:
            _soir(context) ? const Color(0xFF55524a) : const Color(0xFF9B9583),
      );
}

/// Header of a person's page: stepping into their narrow, deep shop.
class InterieurBoutique extends StatelessWidget {
  const InterieurBoutique({super.key, required this.nom});

  final String nom;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 168,
      child: Stack(fit: StackFit.expand, children: [
        SvgPicture.asset('assets/boutique.svg', fit: BoxFit.cover),
        Align(
          alignment: const Alignment(0, -.55),
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
            decoration: BoxDecoration(
              color: const Color(0xFF3C4A2E),
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: const Color(0xFFC9A04A), width: 2),
              boxShadow: const [
                BoxShadow(blurRadius: 6, color: Color(0x55000000))
              ],
            ),
            child: Text(nom,
                style: const TextStyle(
                    fontFamily: 'serif',
                    fontWeight: FontWeight.w700,
                    fontSize: 18,
                    color: Color(0xFFF1E3B0))),
          ),
        ),
      ]),
    );
  }
}
