import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../i18n.dart';
import 'corps_genre.dart' show dateCourte;
import 'rencontre.dart';
import 'scanner.dart';
import '../src/rust/api/reseau.dart';
import 'messages.dart';
import 'vitrine.dart';

/// Meeting people face to face (signed meeting), online invitations, and the contact list.
/// Body of the "Contacts" tab of the network screen.
class Contacts extends StatefulWidget {
  const Contacts({super.key});

  @override
  State<Contacts> createState() => _ContactsState();
}

class _ContactsState extends State<Contacts> {
  List<ContactVue> _contacts = [];
  List<String> _etiquettes = [];

  /// Filter: 'tous', 'recents', 'a_classer', `g:group` or `#hashtag`.
  String _filtre = 'tous';

  /// Newest first instead of alphabetical.
  bool _triRecent = false;

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    final liste = await contacts();
    final etiquettes = await etiquettesUtilisees();
    if (mounted) {
      setState(() {
        _contacts = liste;
        _etiquettes = etiquettes;
        if (_filtre.startsWith('#') &&
            !etiquettes.contains(_filtre.substring(1))) {
          _filtre = 'tous';
        }
      });
    }
  }

  static const _jour = 24 * 3600 * 1000;

  bool _recent(ContactVue c) {
    final t = c.ajouteLeMs;
    return t != null &&
        DateTime.now().millisecondsSinceEpoch - t.toInt() < 30 * _jour;
  }

  /// The contacts shown with the current filter and sort.
  List<ContactVue> get _visibles {
    final liste = _contacts.where((c) {
      if (_filtre == 'recents') return _recent(c);
      if (_filtre == 'a_classer') return c.aClasser;
      if (_filtre.startsWith('g:')) return c.groupe == _filtre.substring(2);
      if (_filtre.startsWith('#')) {
        return c.etiquettes.contains(_filtre.substring(1));
      }
      return true;
    }).toList();
    if (_triRecent || _filtre == 'recents') {
      liste.sort((a, b) =>
          (b.ajouteLeMs?.toInt() ?? 0).compareTo(a.ajouteLeMs?.toInt() ?? 0));
    } else {
      liste.sort((a, b) => a.nom.toLowerCase().compareTo(b.nom.toLowerCase()));
    }
    return liste;
  }

  /// My private hashtags on a Pro or Acquaintance contact.
  Future<void> _modifierEtiquettes(ContactVue c) async {
    final champ =
        TextEditingController(text: c.etiquettes.map((e) => '#$e').join(' '));
    final texte = await showDialog<String>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, maj) => AlertDialog(
          title: Text(tf('Hashtags pour {0}', [c.nom])),
          content: Column(mainAxisSize: MainAxisSize.min, children: [
            Text(
                t('Pour retrouver ce contact plus tard (#plombier, #chorale…). Ils restent sur votre téléphone : personne ne les voit, pas même la personne.'),
                style: Theme.of(context).textTheme.bodySmall),
            const SizedBox(height: 8),
            TextField(
                controller: champ,
                autofocus: true,
                decoration:
                    const InputDecoration(hintText: '#plombier #voisin')),
            if (_etiquettes.isNotEmpty) ...[
              const SizedBox(height: 8),
              Wrap(spacing: 6, runSpacing: 6, children: [
                for (final e in _etiquettes)
                  ActionChip(
                    label: Text('#$e'),
                    onPressed: () => maj(() {
                      if (!champ.text.contains('#$e')) {
                        champ.text = '${champ.text.trim()} #$e'.trim();
                      }
                    }),
                  ),
              ]),
            ],
          ]),
          actions: [
            TextButton(
                onPressed: () => Navigator.pop(context),
                child: Text(t('Annuler'))),
            FilledButton(
                onPressed: () => Navigator.pop(context, champ.text),
                child: Text(t('Enregistrer'))),
          ],
        ),
      ),
    );
    if (texte == null) return;
    final liste = texte
        .split(RegExp(r'[\s,;]+'))
        .where((e) => e.trim().isNotEmpty)
        .toList();
    await _agir(() => definirEtiquettes(cle: c.cle, etiquettes: liste),
        t('Hashtags enregistrés'));
  }

  Future<void> _ajouter(String invitation) async {
    if (!await confirmerInvitation(context, invitation)) return;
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

  /// A scanned or pasted code: a meeting code (rdv1…, or the other's half rdm1…), an online
  /// invitation (inv2…) or a sponsorship (par1…).
  Future<void> _code(String code) async {
    code = code.trim();
    if (code.startsWith('rdv1')) {
      await rencontrerAvecCode(context, code);
      return _charger();
    }
    if (code.startsWith('rdm1')) {
      await conclureAvecMoitie(context, code);
      return _charger();
    }
    if (!code.startsWith('par1')) return _ajouter(code);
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
    final code = await Navigator.of(context).push<String>(MaterialPageRoute(
        builder: (_) => ScannerCode(
            prefixes: const ['rdv1', 'rdm1', 'inv2', 'par1'],
            titre: t('Scanner un code'))));
    if (code != null) await _code(code);
  }

  /// "Meet someone": show my code, then come back to a fresh list.
  Future<void> _montrer() async {
    await Navigator.of(context)
        .push(MaterialPageRoute(builder: (_) => const EcranMontrerRencontre()));
    await _charger();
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
            decoration:
                const InputDecoration(hintText: 'rdv1… / inv2… / par1…')),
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
          Text(t('Rencontrer quelqu\'un'),
              style: Theme.of(context).textTheme.titleMedium),
          const SizedBox(height: 4),
          Text(t(
              'En face à face : l\'un montre son code, l\'autre le scanne, puis vous comparez 4 chiffres. La rencontre est signée par vous deux.')),
          const SizedBox(height: 12),
          Row(
            children: [
              Expanded(
                child: FilledButton.icon(
                  icon: const Icon(Icons.qr_code_2),
                  label: Text(t('Montrer mon code')),
                  onPressed: _montrer,
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: FilledButton.tonalIcon(
                  icon: const Icon(Icons.qr_code_scanner),
                  label: Text(t('Scanner')),
                  onPressed: _scanner,
                ),
              ),
            ],
          ),
          const SizedBox(height: 4),
          Text(
              t('Scannez le code de rencontre d\'une personne en face de vous, ou le code de parrainage qu\'elle vous montre.'),
              style: theme.textTheme.bodySmall),
          const SizedBox(height: 8),
          Wrap(
            spacing: 8,
            children: [
              TextButton.icon(
                icon: const Icon(Icons.send_outlined),
                label: Text(t('Invitation en ligne')),
                onPressed: () => montrerInvitationEnLigne(context),
              ),
              TextButton.icon(
                icon: const Icon(Icons.content_paste),
                label: Text(t('Coller')),
                onPressed: _coller,
              ),
            ],
          ),
          const SizedBox(height: 24),
          Row(children: [
            Expanded(
              child: Text(tf('Mes contacts ({0})', [_contacts.length]),
                  style: Theme.of(context).textTheme.titleMedium),
            ),
            IconButton(
              tooltip: _triRecent
                  ? t('Trier par nom')
                  : t('Les plus récents d\'abord'),
              icon: Icon(_triRecent ? Icons.sort_by_alpha : Icons.schedule),
              onPressed: () => setState(() => _triRecent = !_triRecent),
            ),
          ]),
          _barreFiltres(),
          for (final c in _visibles) _tuile(c, theme),
          if (_visibles.isEmpty && _contacts.isNotEmpty)
            Padding(
              padding: const EdgeInsets.all(16),
              child: Text(t('Aucun contact dans ce filtre.'),
                  style: theme.textTheme.bodySmall,
                  textAlign: TextAlign.center),
            ),
        ],
      ),
    );
  }

  /// Filters: all, recent, to file, each group, each of my hashtags.
  Widget _barreFiltres() {
    final aClasser = _contacts.where((c) => c.aClasser).length;
    final recents = _contacts.where(_recent).length;
    Widget puce(String valeur, String libelle) => Padding(
          padding: const EdgeInsets.only(right: 6),
          child: ChoiceChip(
            label: Text(libelle),
            selected: _filtre == valeur,
            onSelected: (_) => setState(() => _filtre = valeur),
          ),
        );
    return SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(children: [
        puce('tous', t('Tous')),
        if (recents > 0) puce('recents', tf('Récents ({0})', [recents])),
        if (aClasser > 0) puce('a_classer', tf('À classer ({0})', [aClasser])),
        // The French group name is the identifier sent to the core.
        for (final g in const ['Famille', 'Pro', 'Voisins', 'Connaissances'])
          puce('g:$g', t(g)),
        for (final e in _etiquettes) puce('#$e', '#$e'),
      ]),
    );
  }

  Widget _tuile(ContactVue c, ThemeData theme) {
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final details = [
      if (c.distanceKm != null) tf('à {0} km', [c.distanceKm!.round()]),
      if (c.rencontreLeMs != null)
        tf('rencontré·e le {0}', [dateCourte(c.rencontreLeMs!.toInt())])
      else if (c.rencontreEnAttente)
        t('rencontre en attente de sa signature')
      else if (c.aConfirmer)
        t('rencontré·e avant 0.7 : à confirmer')
      else
        t('contact en ligne : rencontrez-vous pour confirmer'),
      if (c.enPause) t('profil en pause'),
      if (c.masque) t('masqué·e'),
      if (c.restreint) t('restreint·e'),
      if (c.aClasser) t('à classer'),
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
                if (c.etiquettes.isNotEmpty)
                  Wrap(spacing: 6, children: [
                    for (final e in c.etiquettes)
                      InkWell(
                        onTap: () => setState(() => _filtre = '#$e'),
                        child: Text('#$e',
                            style: discret?.copyWith(
                                color: theme.colorScheme.tertiary)),
                      ),
                  ]),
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
              'etiquettes' => _modifierEtiquettes(c),
              'confirmer' => _montrer(),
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
              if (c.etiquetable)
                PopupMenuItem(value: 'etiquettes', child: Text(t('Hashtags…'))),
              if (!c.rencontreEnVrai)
                PopupMenuItem(
                    value: 'confirmer',
                    child: Text(t('Confirmer notre rencontre'))),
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
