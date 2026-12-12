import 'package:image_picker/image_picker.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../i18n.dart';

/// Full-screen QR scanner. Returns the first code starting with one of [prefixes], or
/// accepted by [accepte] (Tilo points are https URLs carrying `#pt1.…`, whatever the host).
class ScannerCode extends StatefulWidget {
  const ScannerCode(
      {super.key,
      required this.prefixes,
      required this.titre,
      this.accepte,
      this.consigne});

  /// Expected starts of the code (`rdv1` meeting, `inv2` invitation, `par1` sponsorship, `tilo-noeud1.` node…).
  final List<String> prefixes;
  final String titre;

  /// Other codes to accept (checked after [prefixes]).
  final bool Function(String)? accepte;

  /// Hint under the viewfinder (default: aim at the other phone).
  final String? consigne;

  bool _bon(String valeur) =>
      prefixes.any(valeur.startsWith) || (accepte?.call(valeur) ?? false);

  @override
  State<ScannerCode> createState() => _ScannerCodeState();
}

class _ScannerCodeState extends State<ScannerCode> {
  // QR codes only: faster, and no confusion with other barcodes.
  final _controleur = MobileScannerController(
    formats: const [BarcodeFormat.qrCode],
    detectionSpeed: DetectionSpeed.normal,
  );
  bool _trouve = false;
  String? _illisible;

  @override
  void dispose() {
    _controleur.dispose();
    super.dispose();
  }

  void _lu(BarcodeCapture capture) {
    for (final code in capture.barcodes) {
      final valeur = code.rawValue?.trim();
      if (valeur == null || _trouve) continue;
      if (widget._bon(valeur)) {
        _trouve = true;
        Navigator.of(context).pop(valeur);
        return;
      }
      if (_illisible != valeur) setState(() => _illisible = valeur);
    }
  }

  /// Fallback when the live camera does not start: take a photo with the phone's own camera
  /// app (or pick a screenshot), and read the code in it.
  Future<void> _photo(ImageSource source) async {
    final messager = ScaffoldMessenger.of(context);
    final image = await ImagePicker().pickImage(source: source);
    if (image == null || !mounted) return;
    try {
      final capture = await _controleur
          .analyzeImage(image.path, formats: const [BarcodeFormat.qrCode]);
      for (final code in capture?.barcodes ?? const <Barcode>[]) {
        final valeur = code.rawValue?.trim();
        if (valeur != null && widget._bon(valeur)) {
          if (mounted) Navigator.of(context).pop(valeur);
          return;
        }
      }
      messager.showSnackBar(
          SnackBar(content: Text(t('Aucun code Tilo trouvé sur la photo.'))));
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.titre),
        actions: [
          IconButton(
            icon: const Icon(Icons.photo_camera_outlined),
            tooltip: t('Photographier le code'),
            onPressed: () => _photo(ImageSource.camera),
          ),
          IconButton(
            icon: const Icon(Icons.flashlight_on),
            tooltip: t('Lampe'),
            onPressed: () => _controleur.toggleTorch(),
          ),
          IconButton(
            icon: const Icon(Icons.cameraswitch),
            tooltip: t('Changer de caméra'),
            onPressed: () => _controleur.switchCamera(),
          ),
        ],
      ),
      body: Stack(
        children: [
          MobileScanner(
            controller: _controleur,
            onDetect: _lu,
            errorBuilder: (context, erreur, _) => Center(
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(Icons.no_photography, size: 48),
                    const SizedBox(height: 12),
                    Text(
                      erreur.errorCode ==
                              MobileScannerErrorCode.permissionDenied
                          ? t(
                              "La caméra n'est pas autorisée. Autorisez-la dans les réglages du téléphone, ou utilisez « Coller ».")
                          : tf('La caméra ne démarre pas : {0}', [
                              erreur.errorDetails?.message ??
                                  erreur.errorCode.name
                            ]),
                      textAlign: TextAlign.center,
                    ),
                    const SizedBox(height: 16),
                    FilledButton.icon(
                      icon: const Icon(Icons.photo_camera_outlined),
                      label: Text(t('Photographier le code')),
                      onPressed: () => _photo(ImageSource.camera),
                    ),
                    TextButton.icon(
                      icon: const Icon(Icons.image_outlined),
                      label: Text(t('Choisir une capture d\'écran')),
                      onPressed: () => _photo(ImageSource.gallery),
                    ),
                  ],
                ),
              ),
            ),
          ),
          Align(
            alignment: Alignment.bottomCenter,
            child: Container(
              width: double.infinity,
              color: Colors.black54,
              padding: const EdgeInsets.all(16),
              child: Text(
                _illisible == null
                    ? (widget.consigne ??
                        t("Visez le code de l'autre téléphone, à 20–30 cm."))
                    : t("Ce n'est pas le bon code Tilo."),
                style: const TextStyle(color: Colors.white),
                textAlign: TextAlign.center,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
