import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'corps_genre.dart' show dateCourte;
import 'scanner.dart';

/// Proof of meeting (docs/design/preuve-de-rencontre.md): one person shows a short-lived
/// code, the other scans it, both screens show who the other is and the same 4 digits,
/// both confirm, and the meeting is signed by both.

/// Validity of a meeting code (`noyau::limites::INVITATION_EPHEMERE_MS`).
const _validite = Duration(minutes: 10);

/// "Who signed this and since when", then the 4 digits to compare. Returns `true` when the
/// person confirms that the digits match.
Future<bool> verifierRencontre(BuildContext context, RencontreVue r) async {
  final oui = await showDialog<bool>(
    context: context,
    barrierDismissible: false,
    builder: (context) => AlertDialog(
      title: Text(tf('Rencontrer {0} ?', [r.apercu.nom])),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            CarteApercu(apercu: r.apercu),
            const SizedBox(height: 16),
            Text(t('Comparez ces 4 chiffres avec ceux de l\'autre écran :')),
            const SizedBox(height: 8),
            Center(
              child: Text(r.sas,
                  style: Theme.of(context).textTheme.displayMedium?.copyWith(
                      fontWeight: FontWeight.bold, letterSpacing: 8)),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: Text(t('Ils diffèrent'))),
        FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(t('Ils sont identiques'))),
      ],
    ),
  );
  return oui == true;
}

/// Who the other person is, as my own phone can verify it.
class CarteApercu extends StatelessWidget {
  const CarteApercu({super.key, required this.apercu});

  final ApercuVue apercu;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final a = apercu;
    final lignes = <String>[
      tf('Zone {0} · empreinte {1}', [a.zone, a.empreinte]),
      if (a.dejaRencontre)
        t('Déjà rencontré·e : cela confirme de nouveau votre rencontre.')
      else if (a.dejaContact)
        t('Déjà dans vos contacts : cela confirme votre rencontre.'),
      if (a.parrainsConnus.isNotEmpty)
        tf('Parrainé·e par vos contacts : {0}', [a.parrainsConnus.join(', ')]),
      if (a.connuDepuisMs != null)
        tf('Connu·e depuis le {0}', [dateCourte(a.connuDepuisMs!.toInt())]),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(a.nom, style: theme.textTheme.titleLarge),
        for (final l in lignes) Text(l, style: theme.textTheme.bodyMedium),
        if (a.inconnu)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(
              t('Nouveau pour vous : personne que vous connaissez n\'a rencontré ce compte.'),
              style: theme.textTheme.bodyMedium
                  ?.copyWith(color: theme.colorScheme.error),
            ),
          ),
      ],
    );
  }
}

/// "You met Alice ✓", then file them in a group.
Future<void> rencontreReussie(BuildContext context, ContactVue c) async {
  String? groupe = c.groupe;
  await showDialog<void>(
    context: context,
    builder: (context) => StatefulBuilder(
      builder: (context, setState) => AlertDialog(
        title: Text(tf('Vous avez rencontré {0} ✓', [c.nom])),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(t('La rencontre est signée par vous deux.')),
            const SizedBox(height: 12),
            Text(t('Ranger dans un groupe :')),
            DropdownButton<String?>(
              value: groupe,
              isExpanded: true,
              items: [
                const DropdownMenuItem(value: null, child: Text('—')),
                for (final g in const [
                  'Famille',
                  'Pro',
                  'Voisins',
                  'Connaissances'
                ])
                  DropdownMenuItem(value: g, child: Text(t(g))),
              ],
              onChanged: (g) async {
                setState(() => groupe = g);
                await classer(cle: c.cle, groupeNom: g, niveau: c.niveau);
              },
            ),
          ],
        ),
        actions: [
          FilledButton(
              onPressed: () => Navigator.pop(context),
              child: Text(t('Fermer'))),
        ],
      ),
    ),
  );
}

void _message(BuildContext context, String texte) {
  ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(texte)));
}

/// Scanner's side: I scanned the other person's `rdv1…` code.
Future<void> rencontrerAvecCode(BuildContext context, String code) async {
  final RencontreVue r;
  try {
    r = await scannerRencontre(code: code);
  } catch (e) {
    if (context.mounted) _message(context, tf('Code refusé : {0}', [e]));
    return;
  }
  if (!context.mounted || !await verifierRencontre(context, r)) return;
  if (!context.mounted) return;
  if (r.enLigne) {
    final attente = _attente(
        context, tf('En attente de la confirmation de {0}…', [r.apercu.nom]));
    try {
      final contact = await confirmerRencontre(cle: r.apercu.cle);
      attente.close();
      if (context.mounted) await rencontreReussie(context, contact);
      return;
    } catch (e) {
      attente.close();
      if (!context.mounted) return;
      _message(context, '$e');
    }
  }
  if (context.mounted) await _montrerMaMoitie(context, r);
}

class _Attente {
  _Attente(this._fermer);
  final void Function() _fermer;
  bool _ferme = false;
  void close() {
    if (_ferme) return;
    _ferme = true;
    _fermer();
  }
}

/// A modal "please wait" that the caller closes.
_Attente _attente(BuildContext context, String texte) {
  final navigateur = Navigator.of(context);
  showDialog<void>(
    context: context,
    barrierDismissible: false,
    builder: (_) => AlertDialog(
      content: Row(children: [
        const CircularProgressIndicator(),
        const SizedBox(width: 16),
        Expanded(child: Text(texte)),
      ]),
    ),
  );
  return _Attente(() => navigateur.pop());
}

/// No network: my signed half as a QR code, for the other person to scan.
Future<void> _montrerMaMoitie(BuildContext context, RencontreVue r) async {
  final String code;
  try {
    code = await codeRencontreSansReseau(cle: r.apercu.cle);
  } catch (e) {
    if (context.mounted) _message(context, '$e');
    return;
  }
  if (!context.mounted) return;
  await showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(t('Pas de réseau ? Montrez votre code')),
      content: SizedBox(
        width: 280,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(tf(
                '{0} scanne ce code avec « Scanner ». La rencontre sera complète à votre prochaine synchronisation avec {0}.',
                [r.apercu.nom])),
            const SizedBox(height: 12),
            QrImageView(
                data: code,
                size: 260,
                errorCorrectionLevel: QrErrorCorrectLevel.L,
                backgroundColor: Colors.white),
            Text(r.sas,
                style: Theme.of(context)
                    .textTheme
                    .headlineMedium
                    ?.copyWith(letterSpacing: 6)),
          ],
        ),
      ),
      actions: [
        FilledButton(
            onPressed: () => Navigator.pop(context), child: Text(t('Fermer'))),
      ],
    ),
  );
}

/// Shower's side without network: I scanned the other person's half (`rdm1…`).
Future<void> conclureAvecMoitie(BuildContext context, String code) async {
  final RencontreVue r;
  try {
    r = await lireDemiRencontre(code: code);
  } catch (e) {
    if (context.mounted) _message(context, tf('Code refusé : {0}', [e]));
    return;
  }
  if (!context.mounted || !await verifierRencontre(context, r)) return;
  try {
    final contact = await conclureDemiRencontre(code: code);
    if (context.mounted) await rencontreReussie(context, contact);
  } catch (e) {
    if (context.mounted) _message(context, '$e');
  }
}

/// Scans a meeting code (`rdv1…`, or the other person's half `rdm1…`) and runs the right side
/// of the handshake.
Future<void> scannerPourRencontrer(BuildContext context) async {
  final code = await Navigator.of(context).push<String>(MaterialPageRoute(
      builder: (_) => ScannerCode(
          prefixes: const ['rdv1', 'rdm1'], titre: t('Scanner son code'))));
  if (code == null || !context.mounted) return;
  if (code.startsWith('rdm1')) return conclureAvecMoitie(context, code);
  return rencontrerAvecCode(context, code);
}

/// "Meet someone": my code for 10 minutes (ring countdown, blanked after), and the people
/// who scan it.
class EcranMontrerRencontre extends StatefulWidget {
  const EcranMontrerRencontre({super.key});

  @override
  State<EcranMontrerRencontre> createState() => _EcranMontrerRencontreState();
}

class _EcranMontrerRencontreState extends State<EcranMontrerRencontre> {
  String? _code;
  Object? _erreur;
  DateTime _debut = DateTime.now();
  Timer? _minuteur;
  bool _enCours = false;

  @override
  void initState() {
    super.initState();
    _nouveauCode();
    _minuteur =
        Timer.periodic(const Duration(seconds: 1), (_) => _surveiller());
  }

  @override
  void dispose() {
    _minuteur?.cancel();
    super.dispose();
  }

  Future<void> _nouveauCode() async {
    try {
      final code = await montrerRencontre();
      if (mounted) {
        setState(() {
          _code = code;
          _erreur = null;
          _debut = DateTime.now();
        });
      }
    } catch (e) {
      if (mounted) setState(() => _erreur = e);
    }
  }

  Duration get _reste => _validite - DateTime.now().difference(_debut);

  /// Every second: countdown, and whoever scanned my code.
  Future<void> _surveiller() async {
    if (!mounted) return;
    setState(() {});
    if (_enCours || _code == null || _reste.isNegative) return;
    _enCours = true;
    try {
      final entrantes = await rencontresEntrantes();
      if (entrantes.isNotEmpty && mounted) await _accueillir(entrantes.first);
    } catch (_) {
      // The next tick tries again.
    } finally {
      _enCours = false;
    }
  }

  Future<void> _accueillir(RencontreVue r) async {
    final oui = await verifierRencontre(context, r);
    await deciderRencontre(cle: r.apercu.cle, oui: oui);
    if (!oui || !mounted) return;
    final attente = _attente(
        context, tf('Signature de la rencontre avec {0}…', [r.apercu.nom]));
    for (var i = 0; i < 150; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 800));
      if (await rencontreConclue(cle: r.apercu.cle)) {
        attente.close();
        final contact = (await contacts()).where((c) => c.cle == r.apercu.cle);
        if (mounted && contact.isNotEmpty) {
          await rencontreReussie(context, contact.first);
        }
        return;
      }
    }
    attente.close();
    if (mounted) {
      _message(context,
          t('Pas de réponse : demandez-lui de montrer son code de rencontre, et scannez-le.'));
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final reste = _reste;
    final expire = reste.isNegative;
    final cote = (MediaQuery.of(context).size.width - 64).clamp(220.0, 340.0);
    return Scaffold(
      appBar: AppBar(title: Text(t('Rencontrer quelqu\'un'))),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text(t(
              'Faites scanner ce code par la personne en face de vous. Il ne vaut que 10 minutes et ne sert qu\'en face à face : ne l\'envoyez pas.')),
          const SizedBox(height: 16),
          Center(
            child: _erreur != null
                ? TextButton(
                    onPressed: _nouveauCode,
                    child: Text(tf('Erreur : {0}\nRéessayer', [_erreur])))
                : _code == null
                    ? const SizedBox(
                        height: 220,
                        child: Center(child: CircularProgressIndicator()))
                    : expire
                        ? Column(children: [
                            SizedBox(
                                height: cote,
                                child: Center(
                                    child: Text(t('Code expiré'),
                                        style: theme.textTheme.titleMedium))),
                            FilledButton(
                                onPressed: _nouveauCode,
                                child: Text(t('Nouveau code'))),
                          ])
                        : Stack(alignment: Alignment.center, children: [
                            SizedBox(
                              width: cote + 24,
                              height: cote + 24,
                              child: CircularProgressIndicator(
                                  value: reste.inSeconds / _validite.inSeconds,
                                  strokeWidth: 4),
                            ),
                            QrImageView(
                                data: _code!,
                                size: cote,
                                padding: const EdgeInsets.all(16),
                                errorCorrectionLevel: QrErrorCorrectLevel.L,
                                backgroundColor: Colors.white),
                          ]),
          ),
          if (!expire && _code != null)
            Center(
              child: Text(tf('Encore {0}:{1}', [
                reste.inMinutes,
                (reste.inSeconds % 60).toString().padLeft(2, '0')
              ])),
            ),
          const SizedBox(height: 24),
          OutlinedButton.icon(
            icon: const Icon(Icons.qr_code_scanner),
            label: Text(t('Pas de réseau ? Scanner son code')),
            onPressed: () => scannerPourRencontrer(context),
          ),
        ],
      ),
    );
  }
}

/// My long-lived online invitation (`inv2…`): to send by message; it creates an online
/// contact only.
Future<void> montrerInvitationEnLigne(BuildContext context) async {
  final String code;
  try {
    code = await monInvitation();
  } catch (e) {
    if (context.mounted) _message(context, '$e');
    return;
  }
  if (!context.mounted) return;
  await showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(t('Invitation en ligne')),
      content: SizedBox(
        width: 280,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(t(
                'Valable 30 jours, elle peut être envoyée par message. Elle crée un contact « en ligne » : pour être « rencontrés », il faudra vous voir en vrai.')),
            const SizedBox(height: 12),
            QrImageView(
                data: code,
                size: 240,
                errorCorrectionLevel: QrErrorCorrectLevel.L,
                backgroundColor: Colors.white),
          ],
        ),
      ),
      actions: [
        TextButton.icon(
          icon: const Icon(Icons.copy),
          label: Text(t('Copier')),
          onPressed: () => Clipboard.setData(ClipboardData(text: code)),
        ),
        FilledButton(
            onPressed: () => Navigator.pop(context), child: Text(t('Fermer'))),
      ],
    ),
  );
}

/// Before adding an online contact: who signed this invitation.
Future<bool> confirmerInvitation(BuildContext context, String code) async {
  final ApercuVue a;
  try {
    a = await apercuInvitation(code: code);
  } catch (e) {
    if (context.mounted) _message(context, tf('Invitation refusée : {0}', [e]));
    return false;
  }
  if (!context.mounted) return false;
  final oui = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(t('Ajouter un contact en ligne ?')),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          CarteApercu(apercu: a),
          const SizedBox(height: 12),
          Text(t(
              'Contact « en ligne » : rencontrez-vous en vrai pour le confirmer.')),
        ],
      ),
      actions: [
        TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: Text(t('Annuler'))),
        FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(t('Ajouter'))),
      ],
    ),
  );
  return oui == true;
}
