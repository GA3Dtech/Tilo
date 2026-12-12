import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';
import 'messages.dart';
import 'vitrine.dart';

/// Your invitation as a QR code, and adding contacts face to face.
/// Body of the "Contacts" tab of the network screen.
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
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(tf('{0} ajouté(e)', [contact.nom]))));
      }
    } catch (e) {
      if (mounted)
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(tf('Invitation refusée : {0}', [e]))));
    }
  }

  /// A scanned or pasted code: an invitation (inv1…) or a sponsorship (par1…).
  Future<void> _code(String code) async {
    if (!code.trim().startsWith('par1')) return _ajouter(code);
    final messager = ScaffoldMessenger.of(context);
    try {
      final parrain = await recevoirParrainage(code: code);
      messager.showSnackBar(SnackBar(
          content: Text(tf('{0} se porte garant(e) de vous.', [parrain]))));
    } catch (e) {
      messager.showSnackBar(
          SnackBar(content: Text(tf('Parrainage refusé : {0}', [e]))));
    }
  }

  Future<void> _scanner() async {
    final code = await Navigator.of(context)
        .push<String>(MaterialPageRoute(builder: (_) => const _Scanner()));
    if (code != null) await _code(code);
  }

  Future<void> _agir(Future<void> Function() action, String reussite) async {
    final messager = ScaffoldMessenger.of(context);
    try {
      await action();
      messager.showSnackBar(SnackBar(content: Text(reussite)));
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
    await _charger();
  }

  /// Vouch for a contact, then show them the signed sponsorship to scan.
  Future<void> _parrainer(ContactVue c) async {
    final oui = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Parrainer')),
        content: Text(tf(
            'Vous vous portez garant(e) de {0} : vous l\'avez rencontré(e) en vrai. Si cette personne est sanctionnée, vous perdez aussi des points.',
            [c.nom])),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(t('Parrainer'))),
        ],
      ),
    );
    if (oui != true || !mounted) return;
    String code;
    try {
      code = await parrainer(cle: c.cle);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('$e')));
      }
      return;
    }
    await _charger();
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(tf('Parrainage de {0}', [c.nom])),
        content: SizedBox(
          width: 260,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(t(
                  'Faites scanner ce code par la personne parrainée (onglet Réseau, Scanner) : votre parrainage voyagera ensuite avec ses invitations.')),
              const SizedBox(height: 12),
              QrImageView(data: code, size: 220, backgroundColor: Colors.white),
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
              onPressed: () => Navigator.pop(context),
              child: Text(t('Fermer'))),
        ],
      ),
    );
  }

  Future<void> _coller() async {
    final champ = TextEditingController();
    final code = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Coller une invitation')),
        content: TextField(
            controller: champ,
            maxLines: 4,
            decoration: const InputDecoration(hintText: 'inv1… / par1…')),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, champ.text),
              child: Text(t('Ajouter'))),
        ],
      ),
    );
    if (code != null && code.trim().isNotEmpty) await _code(code);
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return RefreshIndicator(
      onRefresh: _charger,
      child: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text(t('Mon invitation'),
              style: Theme.of(context).textTheme.titleMedium),
          const SizedBox(height: 4),
          Text(t('Faites scanner ce code par un proche que vous rencontrez.')),
          const SizedBox(height: 12),
          Center(
            child: FutureBuilder<String>(
              future: _invitation,
              builder: (context, etat) {
                if (etat.hasError) {
                  return TextButton(
                    onPressed: () =>
                        setState(() => _invitation = monInvitation()),
                    child: Text(tf('Erreur : {0}\nRéessayer', [etat.error])),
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
                    label: Text(t('Copier mon invitation')),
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
            ],
          ),
          const SizedBox(height: 4),
          Text(
              t('Scannez l\'invitation d\'un proche, ou le code de parrainage qu\'il vous montre.'),
              style: theme.textTheme.bodySmall),
          const SizedBox(height: 24),
          Text(tf('Mes contacts ({0})', [_contacts.length]),
              style: Theme.of(context).textTheme.titleMedium),
          for (final c in _contacts) _tuile(c, theme),
        ],
      ),
    );
  }

  Widget _tuile(ContactVue c, ThemeData theme) {
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final details = [
      if (c.distanceKm != null) tf('à {0} km', [c.distanceKm!.round()]),
      if (!c.rencontreEnVrai) t('connu·e en ligne'),
      if (c.enPause) t('profil en pause'),
      if (c.masque) t('masqué·e'),
      if (c.restreint) t('restreint·e'),
    ].join(' · ');
    final parrains = c.parrains.isEmpty
        ? t('pas encore parrainé·e')
        : tf('parrainé·e par {0}',
            [c.parrains.map((n) => n.split(' ').first).join(', ')]);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          CircleAvatar(child: Text(c.nom.characters.first.toUpperCase())),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(c.nom, style: theme.textTheme.titleSmall),
                if (details.isNotEmpty) Text(details, style: discret),
                Text(parrains,
                    style: discret?.copyWith(color: theme.colorScheme.primary)),
                Wrap(
                  spacing: 8,
                  children: [
                    DropdownButton<String?>(
                      value: c.groupe,
                      hint: Text(t('Groupe')),
                      isDense: true,
                      items: [
                        const DropdownMenuItem(value: null, child: Text('—')),
                        // The French group name is the identifier sent to the core.
                        for (final g in const [
                          'Famille',
                          'Pro',
                          'Voisins',
                          'Connaissances'
                        ])
                          DropdownMenuItem(value: g, child: Text(t(g))),
                      ],
                      onChanged: (g) async {
                        await classer(
                            cle: c.cle, groupeNom: g, niveau: c.niveau);
                        _charger();
                      },
                    ),
                    DropdownButton<int>(
                      value: c.niveau,
                      isDense: true,
                      items: [
                        for (final n in const [1, 2, 3])
                          DropdownMenuItem(
                              value: n, child: Text(tf('Niveau {0}', [n]))),
                      ],
                      onChanged: (n) async {
                        await classer(
                            cle: c.cle, groupeNom: c.groupe, niveau: n ?? 3);
                        _charger();
                      },
                    ),
                  ],
                ),
              ],
            ),
          ),
          PopupMenuButton<String>(
            onSelected: (choix) => switch (choix) {
              'page' => ouvrirPersonne(context, c.cle),
              'ecrire' => Navigator.of(context).push(MaterialPageRoute(
                  builder: (_) => EcranConversation(cle: c.cle, nom: c.nom))),
              'parrainer' => _parrainer(c),
              'masquer' => _agir(
                  () => masquer(cle: c.cle, oui: !c.masque),
                  c.masque
                      ? t('Ses posts s\'affichent de nouveau')
                      : t('Masqué : ses posts ne s\'affichent plus')),
              'restreindre' => _agir(
                  () => restreindre(cle: c.cle, oui: !c.restreint),
                  c.restreint
                      ? t('Plus restreint·e : vos posts lui parviennent de nouveau')
                      : t('Restreint·e : ne reçoit plus rien de vous, et ce qu\'il ou elle a déjà disparaît au prochain échange')),
              _ => null,
            },
            itemBuilder: (_) => [
              PopupMenuItem(value: 'page', child: Text(t('Voir sa vitrine'))),
              PopupMenuItem(value: 'ecrire', child: Text(t('Écrire'))),
              if (!c.parraineParMoi)
                PopupMenuItem(
                  value: 'parrainer',
                  enabled: c.rencontreEnVrai,
                  child: Text(t('Parrainer')),
                ),
              PopupMenuItem(
                value: 'masquer',
                child: Text(c.masque ? t('Démasquer') : t('Masquer')),
              ),
              PopupMenuItem(
                value: 'restreindre',
                child: Text(
                    c.restreint ? t('Ne plus restreindre') : t('Restreindre')),
              ),
            ],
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
      appBar: AppBar(title: Text(t('Scanner un code'))),
      body: MobileScanner(
        onDetect: (capture) {
          final valeur = capture.barcodes.firstOrNull?.rawValue;
          // An invitation (inv1…) or a sponsorship code (par1…).
          if (!_trouve &&
              valeur != null &&
              (valeur.startsWith('inv1') || valeur.startsWith('par1'))) {
            _trouve = true;
            Navigator.of(context).pop(valeur);
          }
        },
      ),
    );
  }
}
