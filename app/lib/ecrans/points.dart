import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../i18n.dart';
import '../src/rust/api/passages.dart';
import '../src/rust/api/points.dart';
import '../src/rust/api/reseau.dart' show suivreQuartier;
import 'corps_genre.dart' show dateCourte;
import 'passages.dart';
import 'scanner.dart';

// Tilo points (docs/design/points-tilo.md): signed public objects attached to a place or a
// thing. They are things in the arcaded street (design/IDENTITE.md): shop windows under the
// arches, market stalls, notices on the fountain, a question under the linden, a book box.

const _vertNuit = Color(0xFF1E3B17);

/// Icon and place in the street of a point.
(IconData, String) elementRue(PointVue p) => switch (p.genre) {
      'vitrine' => (Icons.storefront, t('Vitrine sous les arcades')),
      'annonce' => p.pret
          ? (Icons.handyman, t('Étal : objet à prêter'))
          : (Icons.sell_outlined, t('Étal du marché')),
      'recherche' => (Icons.campaign_outlined, t('Avis sur la fontaine')),
      'question' => (Icons.park_outlined, t('Question sous le tilleul')),
      'article' => (Icons.article_outlined, t('Soupirail de la cave')),
      _ => switch (p.lieu) {
          'boite_a_livres' => (Icons.menu_book, t('Boîte à livres')),
          'pilier' => (Icons.view_column_outlined, t('Pilier public')),
          'evenement' => (Icons.celebration_outlined, t('Lampions de la fête')),
          'sentier' || 'cabane' => (Icons.hiking, t('Poteau de randonnée')),
          'immeuble' => (Icons.door_front_door_outlined, t("Porte d'immeuble")),
          _ => (Icons.place_outlined, t('Lieu')),
        },
    };

String etatPoint(PointVue p) => switch (p.retrait) {
      'vendu' => t('Vendu'),
      'trouve' => t('Retrouvé'),
      'retire' => t('Retiré'),
      _ => p.expireLeMs <= DateTime.now().millisecondsSinceEpoch
          ? tf('Expiré le {0}', [dateCourte(p.expireLeMs)])
          : tf('Expire le {0}', [dateCourte(p.expireLeMs)]),
    };

String lienSignataire(CarteVue c) => switch (c.lien) {
      'moi' => t('Vous'),
      'contact' => t('Un de vos contacts'),
      'verifie' => tf('Vérifié via {0}', [c.lienNom]),
      'connu_via' => tf('Connu·e via {0}', [c.lienNom]),
      'parraine' => tf('Parrainé·e par {0}, que vous connaissez', [c.lienNom]),
      _ => t("Personne que vous connaissez ne s'en porte garant"),
    };

/// Scans a poster or a sticker, then opens the point (signer card first).
Future<void> scannerUnPoint(BuildContext context) async {
  final code = await Navigator.of(context).push<String>(MaterialPageRoute(
      builder: (_) => ScannerCode(
          prefixes: const ['pt1.'],
          accepte: (v) => estUnPoint(texte: v),
          titre: t('Scanner un point'),
          consigne: t("Visez le QR de l'affiche ou de l'autocollant."))));
  if (code != null && context.mounted) await ouvrirCodePoint(context, code);
}

/// Opens a scanned code. `accueil`: the app was opened from this point (App Link or first
/// launch): it is followed at once, as the owner decided (design decision 11).
Future<void> ouvrirCodePoint(BuildContext context, String code,
    {bool accueil = false}) async {
  final messager = ScaffoldMessenger.of(context);
  final navigateur = Navigator.of(context);
  try {
    final scan = await scannerPoint(code: code);
    await navigateur.push(MaterialPageRoute(
        builder: (_) => PointEcran(scan: scan, accueil: accueil)));
  } catch (e) {
    messager.showSnackBar(
        SnackBar(content: Text(tf('Ce point ne se vérifie pas : {0}', [e]))));
  }
}

/// The "Points" tab of the Network screen: points I know, scan and create.
class PointsTilo extends StatefulWidget {
  const PointsTilo({super.key});

  @override
  State<PointsTilo> createState() => _PointsTiloState();
}

class _PointsTiloState extends State<PointsTilo> {
  List<PointVue> _points = [];

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    try {
      final liste = await points();
      if (mounted) setState(() => _points = liste);
    } catch (_) {
      // Node not ready yet.
    }
    // Community mailboxes of my points and passage contacts: learn their address.
    apprendreBoites();
  }

  Future<void> _ouvrir(PointVue p) async {
    final scan = await ouvrirPoint(id: p.id);
    if (!mounted) return;
    await Navigator.of(context)
        .push(MaterialPageRoute(builder: (_) => PointEcran(scan: scan)));
    _charger();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final discret = theme.textTheme.bodySmall
        ?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    return RefreshIndicator(
      onRefresh: _charger,
      child: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text(
              t('Des objets signés, accrochés à un lieu ou à une chose : un étal, une vitrine, un avis sur la fontaine. Scanner ne contacte personne ; le QR ne contient jamais d\'adresse.'),
              style: discret),
          const SizedBox(height: 12),
          Wrap(spacing: 8, runSpacing: 8, children: [
            FilledButton.icon(
              icon: const Icon(Icons.qr_code_scanner),
              label: Text(t('Scanner un point')),
              onPressed: () async {
                await scannerUnPoint(context);
                _charger();
              },
            ),
            OutlinedButton.icon(
              icon: const Icon(Icons.add),
              label: Text(t('Créer un point')),
              onPressed: () async {
                await Navigator.of(context).push(
                    MaterialPageRoute(builder: (_) => const CreerPoint()));
                _charger();
              },
            ),
            OutlinedButton.icon(
              icon: const Icon(Icons.forum_outlined),
              label: Text(t('Contacts de passage')),
              onPressed: () => Navigator.of(context)
                  .push(MaterialPageRoute(builder: (_) => const Passages())),
            ),
          ]),
          const SizedBox(height: 12),
          if (_points.isEmpty)
            Padding(
              padding: const EdgeInsets.all(24),
              child: Text(
                  t("Aucun point pour l'instant : scannez une affiche, ou imprimez le vôtre."),
                  textAlign: TextAlign.center),
            ),
          for (final p in _points)
            Builder(builder: (context) {
              final (icone, lieu) = elementRue(p);
              return Card(
                child: ListTile(
                  enabled: true,
                  leading: Icon(icone,
                      color: p.vivant ? theme.colorScheme.primary : null),
                  title: Text(p.titre),
                  subtitle: Text('$lieu · ${p.auteur} · ${etatPoint(p)}'),
                  trailing: p.suivi ? const Icon(Icons.bookmark) : null,
                  onTap: () => _ouvrir(p),
                ),
              );
            }),
        ],
      ),
    );
  }
}

/// The signer card: who signed, how I know them, and every warning, before anything else.
class CarteSignataireWidget extends StatelessWidget {
  const CarteSignataireWidget({super.key, required this.carte});

  final CarteVue carte;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final alerte = carte.alerteAncienNom != null;
    final prudence = carte.compteRecent ||
        carte.expire ||
        carte.retrait != null ||
        (carte.domaine != null && !carte.domaineVerifie);
    final bord = alerte
        ? theme.colorScheme.error
        : prudence
            ? const Color(0xFFE9C440)
            : theme.colorScheme.primary;
    Widget bandeau(String texte, {bool rouge = false}) => Container(
          width: double.infinity,
          margin: const EdgeInsets.only(top: 6),
          padding: const EdgeInsets.all(8),
          decoration: BoxDecoration(
            color: rouge
                ? theme.colorScheme.errorContainer
                : const Color(0x40E9C440),
            borderRadius: BorderRadius.circular(8),
          ),
          child: Text(texte,
              style: rouge
                  ? TextStyle(
                      color: theme.colorScheme.onErrorContainer,
                      fontWeight: FontWeight.w600)
                  : null),
        );
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        border: Border.all(color: bord, width: 2),
        borderRadius: BorderRadius.circular(14),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(t('Signé par'), style: theme.textTheme.bodySmall),
          Text(carte.nom,
              style: theme.textTheme.titleLarge
                  ?.copyWith(fontFamily: 'serif', fontWeight: FontWeight.w700)),
          Tooltip(
            message: t(
                'Empreinte : trois mots tirés de la clé, imprimés sous chaque QR'),
            child: Text(carte.mots,
                style: TextStyle(
                    fontFamily: 'monospace',
                    fontWeight: FontWeight.w700,
                    color: theme.colorScheme.primary)),
          ),
          if (carte.motsAffiche != carte.mots)
            Text(tf("Sur l'affiche : {0}", [carte.motsAffiche]),
                style: theme.textTheme.bodySmall),
          const SizedBox(height: 6),
          Text(lienSignataire(carte)),
          if (carte.parrains.isNotEmpty && carte.lien != 'parraine')
            Text(tf('Parrainé·e par {0}', [carte.parrains.join(', ')]),
                style: theme.textTheme.bodySmall),
          if (alerte)
            bandeau(
                tf('Attention : la dernière fois, ce lieu était signé par {0}. Autocollant collé par-dessus ?',
                    [carte.alerteAncienNom]),
                rouge: true),
          if (carte.compteRecent)
            bandeau(t('Nouveau compte : connu depuis moins de 30 jours.')),
          if (carte.retrait != null)
            bandeau(t('Ce point a été retiré par son auteur.')),
          if (carte.expire) bandeau(t('Ce point a expiré.')),
          if (carte.domaine != null)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                  carte.domaineVerifie
                      ? tf('Vérifié via {0}', [carte.domaine])
                      : tf('Se dit lié à {0} : pas encore vérifié',
                          [carte.domaine]),
                  style: theme.textTheme.titleSmall),
            ),
        ],
      ),
    );
  }
}

/// A point: its signer card first, then the point and what I can do with it.
class PointEcran extends StatefulWidget {
  const PointEcran({super.key, required this.scan, this.accueil = false});

  final ScanVue scan;

  /// Opened from a link or on first launch: follow it at once.
  final bool accueil;

  @override
  State<PointEcran> createState() => _PointEcranState();
}

class _PointEcranState extends State<PointEcran> {
  late ScanVue _scan = widget.scan;
  bool _accueil = false;
  bool _proposerQuartier = false;
  bool _quartier = true;
  int? _monVote;
  VotesVue? _votes;

  PointVue get _p => _scan.point;

  @override
  void initState() {
    super.initState();
    if (widget.accueil) _arriver();
    _chargerVotes();
  }

  Future<void> _chargerVotes() async {
    if (_p.genre != 'question') return;
    try {
      final mon = await monVotePoint(id: _p.id);
      final votes = await votesPoint(id: _p.id);
      if (mounted) {
        setState(() {
          _monVote = mon;
          _votes = votes;
        });
      }
    } catch (_) {
      // Node not ready yet.
    }
  }

  /// Contact the author, or "I saw it" on a lost/found point: opens a passage contact.
  Future<void> _repondre() async {
    final messager = ScaffoldMessenger.of(context);
    final vu = _p.genre == 'recherche';
    final texte = await demanderTexte(
        context,
        vu
            ? t("Où et quand l'avez-vous vu ?")
            : _p.genre == 'annonce'
                ? t('Votre message au vendeur')
                : t("Votre message à l'auteur"));
    if (texte == null || texte.trim().isEmpty) return;
    try {
      if (vu) {
        await signalerVu(id: _p.id, texte: texte);
      } else {
        await contacterPoint(id: _p.id, texte: texte);
      }
      messager.showSnackBar(SnackBar(
          content: Text(t(
              'Envoyé, scellé. La réponse arrivera dans vos contacts de passage.'))));
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  Future<void> _voter(int choix) async {
    final messager = ScaffoldMessenger.of(context);
    try {
      await voterPoint(id: _p.id, choix: choix);
      await _chargerVotes();
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  Future<void> _arriver() async {
    if (!_p.vivant || _p.deMoi) return;
    try {
      if (!_p.suivi) await suivrePoint(id: _p.id, oui: true);
      final premiere = await premiereFois(quoi: 'accueil_point');
      if (!mounted) return;
      setState(() {
        _accueil = true;
        _proposerQuartier = premiere;
      });
      await _recharger();
    } catch (_) {
      // Too many points from this author, expired…: the card still shows.
    }
  }

  Future<void> _recharger() async {
    try {
      final s = await ouvrirPoint(id: _p.id);
      if (mounted) setState(() => _scan = s);
    } catch (_) {
      // Not kept on this phone (expired): keep the scanned copy.
    }
  }

  Future<void> _agir(Future<void> Function() action) async {
    final messager = ScaffoldMessenger.of(context);
    try {
      await action();
      await _recharger();
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  Future<void> _nouvelle() async {
    final controle = TextEditingController();
    final texte = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Une nouvelle pour ceux qui suivent')),
        content: TextField(
            controller: controle, maxLength: 280, maxLines: 3, autofocus: true),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, controle.text),
              child: Text(t('Publier'))),
        ],
      ),
    );
    if (texte != null && texte.trim().isNotEmpty) {
      await _agir(() => publierDansPoint(id: _p.id, texte: texte));
    }
  }

  /// Fetches the claimed domain's `.well-known/tilo.json` (https, no redirect).
  Future<void> _verifierDomaine(String domaine) async {
    final messager = ScaffoldMessenger.of(context);
    final url = urlTiloJson(domaine: domaine);
    if (url.isEmpty) return;
    final client = HttpClient()
      ..connectionTimeout = const Duration(seconds: 10);
    try {
      final requete = await client.getUrl(Uri.parse(url));
      requete.followRedirects = false;
      final reponse = await requete.close();
      if (reponse.statusCode != 200) {
        throw HttpException('HTTP ${reponse.statusCode}');
      }
      final corps = await reponse.transform(utf8.decoder).join();
      final ok = await enregistrerVerification(
          domaine: domaine, cle: _scan.carte.cle, json: corps);
      messager.showSnackBar(SnackBar(
          content: Text(ok
              ? tf('Vérifié via {0}', [domaine])
              : tf("{0} ne liste pas cette clé.", [domaine]))));
      await _recharger();
    } catch (e) {
      messager.showSnackBar(
          SnackBar(content: Text(tf('Vérification impossible : {0}', [e]))));
    } finally {
      client.close();
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final p = _p;
    final (icone, lieu) = elementRue(p);
    final fin = switch (p.genre) {
      'recherche' => ('trouve', t('Marquer retrouvé')),
      'annonce' when !p.pret => ('vendu', t('Marquer vendu')),
      _ => ('retire', t('Retirer')),
    };
    final prix = p.genre != 'annonce'
        ? null
        : p.pret
            ? t('À prêter')
            : p.prixCentimes != null
                ? 'CHF ${(p.prixCentimes! / 100).toStringAsFixed(2)}'
                : t('À donner');
    final recherche = p.genre != 'recherche'
        ? null
        : switch ((p.perdu, p.animal)) {
            (true, true) => t('Animal perdu'),
            (false, true) => t('Animal trouvé'),
            (true, false) => t('Objet perdu'),
            (false, false) => t('Objet trouvé'),
          };
    return Scaffold(
      appBar: AppBar(title: Text(t('Point Tilo'))),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          CarteSignataireWidget(carte: _scan.carte),
          if (_scan.carte.domaine != null && !_scan.carte.domaineVerifie)
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton.icon(
                icon: const Icon(Icons.verified_outlined),
                label: Text(tf('Vérifier {0}', [_scan.carte.domaine])),
                onPressed: () => _verifierDomaine(_scan.carte.domaine!),
              ),
            ),
          if (_accueil)
            Card(
              margin: const EdgeInsets.only(top: 12),
              child: Padding(
                padding: const EdgeInsets.all(12),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(t(
                        'Vous suivez maintenant ce point : ses nouvelles arriveront dans votre fil. Vous pouvez arrêter quand vous voulez.')),
                    if (_proposerQuartier)
                      SwitchListTile(
                        contentPadding: EdgeInsets.zero,
                        value: _quartier,
                        title: Text(t('Suivre aussi le quartier (5 km)')),
                        onChanged: (v) => setState(() => _quartier = v),
                      ),
                    if (_proposerQuartier)
                      FilledButton(
                        onPressed: () async {
                          if (_quartier) await suivreQuartier(rayonKm: 5);
                          if (mounted) {
                            setState(() => _proposerQuartier = false);
                          }
                        },
                        child: Text(t('Continuer')),
                      ),
                  ],
                ),
              ),
            ),
          const SizedBox(height: 16),
          Row(children: [
            Icon(icone, color: theme.colorScheme.primary),
            const SizedBox(width: 8),
            Expanded(child: Text(lieu, style: theme.textTheme.labelLarge)),
          ]),
          const SizedBox(height: 4),
          Text(p.titre, style: theme.textTheme.headlineSmall),
          if (prix != null) Text(prix, style: theme.textTheme.titleMedium),
          if (recherche != null)
            Text(recherche, style: theme.textTheme.titleMedium),
          if (p.horaires != null) Text(tf('Horaires : {0}', [p.horaires])),
          if (p.texte.isNotEmpty)
            Padding(
                padding: const EdgeInsets.only(top: 8), child: Text(p.texte)),
          if (p.genre == 'question') ...[
            const SizedBox(height: 8),
            Text(tf('Question consultative, clôture le {0}',
                [dateCourte(p.clotureMs ?? 0)])),
            if (_votes != null) ...[
              for (var i = 0; i < p.options.length; i++)
                Text(
                    '• ${p.options[i]} : ${_votes!.voix.elementAtOrNull(i) ?? 0}'),
              Text(
                  tf('{0} votes reçus, dont {1} de vos contacts (signés, consultatifs).',
                      [_votes!.votants, _votes!.votantsConnus]),
                  style: theme.textTheme.bodySmall),
            ] else if (_monVote != null) ...[
              for (final o in p.options) Text('• $o'),
              Text(tf('Vous avez voté : {0}',
                  [p.options.elementAtOrNull(_monVote!) ?? ''])),
            ] else if (!p.deMoi && p.vivant) ...[
              Text(
                  t("Votre vote est visible de l'auteur (comme à main levée)."),
                  style: theme.textTheme.bodySmall),
              Wrap(spacing: 8, children: [
                for (var i = 0; i < p.options.length; i++)
                  OutlinedButton(
                      onPressed: () => _voter(i), child: Text(p.options[i])),
              ]),
            ] else
              for (final o in p.options) Text('• $o'),
          ],
          const SizedBox(height: 8),
          Text(
              '${tf('Signé le {0}', [
                    dateCourte(p.signeLeMs)
                  ])} · ${etatPoint(p)} · ${tf('Zone {0}', [p.zone])}',
              style: theme.textTheme.bodySmall),
          if (p.nouvelles.isNotEmpty) ...[
            const SizedBox(height: 12),
            Text(t('Nouvelles'), style: theme.textTheme.titleSmall),
            for (final n in p.nouvelles.take(5))
              ListTile(
                  dense: true,
                  leading: const Icon(Icons.chevron_right),
                  title: Text(n)),
          ],
          const SizedBox(height: 16),
          Wrap(spacing: 8, runSpacing: 8, children: [
            if (!p.deMoi && p.vivant)
              FilledButton.tonalIcon(
                icon:
                    Icon(p.suivi ? Icons.bookmark_remove : Icons.bookmark_add),
                label:
                    Text(p.suivi ? t('Ne plus suivre') : t('Suivre ce point')),
                onPressed: () =>
                    _agir(() => suivrePoint(id: p.id, oui: !p.suivi)),
              ),
            if (p.vivant && (p.deMoi || p.genre == 'lieu'))
              OutlinedButton.icon(
                icon: const Icon(Icons.edit_note),
                label: Text(t('Publier une nouvelle')),
                onPressed: _nouvelle,
              ),
            if (p.deMoi)
              OutlinedButton.icon(
                icon: const Icon(Icons.print_outlined),
                label: Text(t('Imprimer')),
                onPressed: () => Navigator.of(context).push(
                    MaterialPageRoute(builder: (_) => ImprimerPoint(point: p))),
              ),
            if (p.deMoi && p.retrait == null)
              OutlinedButton.icon(
                icon: const Icon(Icons.update),
                label: Text(t('Renouveler')),
                onPressed: () => _agir(() => renouvelerPoint(id: p.id)),
              ),
            if (p.deMoi && p.vivant)
              OutlinedButton.icon(
                icon: const Icon(Icons.check_circle_outline),
                label: Text(fin.$2),
                onPressed: () =>
                    _agir(() => retirerPoint(id: p.id, motif: fin.$1)),
              ),
          ]),
          if (!p.deMoi && p.vivant && p.genre != 'question') ...[
            const SizedBox(height: 12),
            FilledButton.icon(
              icon: Icon(p.genre == 'recherche'
                  ? Icons.visibility_outlined
                  : Icons.mail_outline),
              label: Text(p.genre == 'recherche'
                  ? t("J'ai vu !")
                  : p.genre == 'annonce'
                      ? t('Contacter le vendeur')
                      : t("Écrire à l'auteur")),
              onPressed: _repondre,
            ),
            Text(
                t("Message scellé : seul l'auteur du point peut le lire. Il passe par un contact commun ou la boîte aux lettres du quartier."),
                style: theme.textTheme.bodySmall),
          ],
        ],
      ),
    );
  }
}

/// Creating a point: kind, title, a few words; gated by the tier and weekly quotas.
class CreerPoint extends StatefulWidget {
  const CreerPoint({super.key});

  @override
  State<CreerPoint> createState() => _CreerPointState();
}

const _sortes = [
  ('vente', Icons.sell_outlined, 'Vendre un objet'),
  ('don', Icons.volunteer_activism_outlined, 'Donner un objet'),
  ('pret', Icons.handyman, 'Prêter un objet'),
  ('perdu', Icons.campaign_outlined, 'Perdu'),
  ('trouve', Icons.campaign_outlined, 'Trouvé'),
  ('vitrine', Icons.storefront, 'Vitrine de magasin'),
  ('lieu', Icons.place_outlined, 'Lieu'),
  ('question', Icons.park_outlined, 'Question au quartier'),
];

const _lieux = [
  ('boite_a_livres', 'Boîte à livres'),
  ('immeuble', "Porte d'immeuble"),
  ('sentier', 'Poteau de randonnée'),
  ('evenement', 'Lampions de la fête'),
  ('autre', 'Lieu'),
];

String _typeDe(String sorte) => switch (sorte) {
      'vente' || 'don' || 'pret' => 'annonce',
      'perdu' || 'trouve' => 'recherche',
      _ => sorte,
    };

class _CreerPointState extends State<CreerPoint> {
  String _sorte = 'vente';
  String _lieu = 'boite_a_livres';
  bool _animal = true;
  int _jours = 7;
  final _titre = TextEditingController();
  final _texte = TextEditingController();
  final _prix = TextEditingController();
  final _horaires = TextEditingController();
  final _options = TextEditingController();
  List<DroitPointVue> _droits = [];

  @override
  void initState() {
    super.initState();
    droitsPoints().then((d) {
      if (mounted) setState(() => _droits = d);
    });
  }

  @override
  void dispose() {
    for (final c in [_titre, _texte, _prix, _horaires, _options]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _creer() async {
    final messager = ScaffoldMessenger.of(context);
    final navigateur = Navigator.of(context);
    final prix = double.tryParse(_prix.text.trim().replaceAll(',', '.'));
    try {
      final p = await creerPoint(
        genre: _sorte,
        titre: _titre.text,
        texte: _texte.text,
        prixCentimes: prix == null ? null : (prix * 100).round(),
        animal: _animal,
        horaires: _horaires.text,
        lieu: _lieu,
        options: _options.text.split(','),
        jours: _jours,
      );
      navigateur.pushReplacement(
          MaterialPageRoute(builder: (_) => ImprimerPoint(point: p)));
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final type = _typeDe(_sorte);
    final droit = _droits.where((d) => d.genre == type).firstOrNull;
    return Scaffold(
      appBar: AppBar(title: Text(t('Créer un point'))),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Wrap(spacing: 6, runSpacing: 6, children: [
            for (final (code, icone, nom) in _sortes)
              ChoiceChip(
                avatar: Icon(icone, size: 18),
                label: Text(t(nom)),
                selected: _sorte == code,
                onSelected: (_) => setState(() => _sorte = code),
              ),
          ]),
          if (droit != null)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Text(
                  droit.quota == 0
                      ? tf('Débloqué au palier « {0} » : encore {1} points',
                          [t(droit.palierRequis), droit.pointsManquants])
                      : tf('{0} sur {1} cette semaine',
                          [droit.utilises, droit.quota]),
                  style: theme.textTheme.bodySmall),
            ),
          const SizedBox(height: 12),
          TextField(
              controller: _titre,
              maxLength: 80,
              decoration: InputDecoration(labelText: t('Titre'))),
          TextField(
              controller: _texte,
              maxLength: 280,
              maxLines: 4,
              decoration: InputDecoration(
                  labelText: t(
                      'Quelques mots (280 caractères au plus, ils tiennent dans le QR)'))),
          if (_sorte == 'vente')
            TextField(
                controller: _prix,
                keyboardType:
                    const TextInputType.numberWithOptions(decimal: true),
                decoration: InputDecoration(labelText: t('Prix en francs'))),
          if (_sorte == 'perdu' || _sorte == 'trouve')
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              value: _animal,
              title: Text(t('Un animal')),
              onChanged: (v) => setState(() => _animal = v),
            ),
          if (_sorte == 'vitrine')
            TextField(
                controller: _horaires,
                maxLength: 80,
                decoration: InputDecoration(labelText: t('Horaires'))),
          if (_sorte == 'lieu')
            DropdownButton<String>(
              value: _lieu,
              items: [
                for (final (code, nom) in _lieux)
                  DropdownMenuItem(value: code, child: Text(t(nom))),
              ],
              onChanged: (v) => setState(() => _lieu = v ?? 'autre'),
            ),
          if (_sorte == 'question') ...[
            TextField(
                controller: _options,
                decoration: InputDecoration(
                    labelText:
                        t('Options, séparées par des virgules (2 à 5)'))),
            Row(children: [
              Text(tf('Clôture dans {0} jours', [_jours])),
              Expanded(
                child: Slider(
                  value: _jours.toDouble(),
                  min: 1,
                  max: 14,
                  divisions: 13,
                  onChanged: (v) => setState(() => _jours = v.round()),
                ),
              ),
            ]),
          ],
          const SizedBox(height: 8),
          Text(
              t('Le QR contiendra le point signé, jamais votre adresse ni une invitation.'),
              style: theme.textTheme.bodySmall),
          const SizedBox(height: 12),
          FilledButton.icon(
            icon: const Icon(Icons.draw_outlined),
            label: Text(t('Signer et imprimer')),
            onPressed: _creer,
          ),
        ],
      ),
    );
  }
}

/// Printing a point: a sticker or a poster, with the QR, the signer's name and three-word
/// fingerprint, the dates and the three promises; saved as a PNG.
class ImprimerPoint extends StatefulWidget {
  const ImprimerPoint({super.key, required this.point});

  final PointVue point;

  @override
  State<ImprimerPoint> createState() => _ImprimerPointState();
}

class _ImprimerPointState extends State<ImprimerPoint> {
  String _format = 'affiche';
  ImpressionVue? _impression;
  String? _erreur;
  final _cle = GlobalKey();

  @override
  void initState() {
    super.initState();
    _preparer();
  }

  Future<void> _preparer() async {
    try {
      final i = await imprimerPoint(id: widget.point.id, format: _format);
      if (mounted) {
        setState(() {
          _impression = i;
          _erreur = null;
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _impression = null;
          _erreur = '$e';
        });
      }
    }
  }

  Future<void> _png() async {
    final messager = ScaffoldMessenger.of(context);
    try {
      final rendu =
          _cle.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      final image = await rendu.toImage(pixelRatio: 4);
      final octets = await image.toByteData(format: ui.ImageByteFormat.png);
      Directory? dossier;
      try {
        dossier = await getExternalStorageDirectory();
      } catch (_) {
        dossier = null;
      }
      dossier ??= await getApplicationDocumentsDirectory();
      final fichier = File(
          '${dossier.path}/tilo-point-${widget.point.id.substring(0, 8)}-$_format.png');
      await fichier.writeAsBytes(octets!.buffer.asUint8List());
      messager.showSnackBar(SnackBar(
          content: Text(tf('Image enregistrée : {0}', [fichier.path]))));
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  @override
  Widget build(BuildContext context) {
    final i = _impression;
    return Scaffold(
      appBar: AppBar(title: Text(t('Imprimer'))),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          SegmentedButton<String>(
            segments: [
              ButtonSegment(
                  value: 'autocollant', label: Text(t('Autocollant'))),
              ButtonSegment(value: 'affiche', label: Text(t('Affiche'))),
            ],
            selected: {_format},
            onSelectionChanged: (s) {
              setState(() => _format = s.first);
              _preparer();
            },
          ),
          const SizedBox(height: 12),
          if (_erreur != null) Text(_erreur!),
          if (i != null) ...[
            Center(
              child: FittedBox(
                child: RepaintBoundary(
                  key: _cle,
                  child: AffichePoint(
                      point: widget.point,
                      impression: i,
                      autocollant: _format == 'autocollant'),
                ),
              ),
            ),
            const SizedBox(height: 8),
            Text(
                tf('Le code ({0} caractères, aucune adresse personnelle)',
                    [i.caracteres]),
                style: Theme.of(context).textTheme.bodySmall),
            if (i.parrainagesLaisses > 0)
              Text(
                  tf('{0} parrainage(s) laissé(s) de côté pour que le code tienne.',
                      [i.parrainagesLaisses]),
                  style: Theme.of(context).textTheme.bodySmall),
            const SizedBox(height: 12),
            Wrap(spacing: 8, runSpacing: 8, children: [
              FilledButton.icon(
                icon: const Icon(Icons.image_outlined),
                label: Text(t('Enregistrer en PNG')),
                onPressed: _png,
              ),
              OutlinedButton.icon(
                icon: const Icon(Icons.copy),
                label: Text(t('Copier le lien')),
                onPressed: () => Clipboard.setData(ClipboardData(text: i.url)),
              ),
            ]),
          ],
        ],
      ),
    );
  }
}

/// The printed point (always dark on white, whatever the theme).
class AffichePoint extends StatelessWidget {
  const AffichePoint(
      {super.key,
      required this.point,
      required this.impression,
      required this.autocollant});

  final PointVue point;
  final ImpressionVue impression;
  final bool autocollant;

  @override
  Widget build(BuildContext context) {
    const encre = TextStyle(color: _vertNuit);
    final largeur = autocollant ? 250.0 : 420.0;
    return Container(
      width: largeur,
      color: Colors.white,
      padding: const EdgeInsets.all(16),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(point.titre,
              textAlign: TextAlign.center,
              style: TextStyle(
                  color: _vertNuit,
                  fontFamily: 'serif',
                  fontWeight: FontWeight.w700,
                  fontSize: autocollant ? 18 : 28)),
          if (!autocollant && point.texte.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child:
                  Text(point.texte, textAlign: TextAlign.center, style: encre),
            ),
          const SizedBox(height: 8),
          QrImageView(
              data: impression.url,
              size: largeur - 32,
              errorCorrectionLevel: QrErrorCorrectLevel.M,
              backgroundColor: Colors.white,
              eyeStyle: const QrEyeStyle(
                  eyeShape: QrEyeShape.square, color: _vertNuit),
              dataModuleStyle: const QrDataModuleStyle(
                  dataModuleShape: QrDataModuleShape.square, color: _vertNuit)),
          Text('${point.auteur} · ${impression.mots}',
              textAlign: TextAlign.center,
              style: encre.copyWith(fontWeight: FontWeight.w700)),
          Text(
              tf('Signé le {0} · expire le {1}',
                  [dateCourte(point.signeLeMs), dateCourte(point.expireLeMs)]),
              textAlign: TextAlign.center,
              style: encre.copyWith(fontSize: 11)),
          const SizedBox(height: 6),
          if (autocollant)
            Text(t('Pas de publicité.'), style: encre.copyWith(fontSize: 11))
          else
            for (final promesse in [
              t('Pas de publicité.'),
              t('Vos données restent sur votre téléphone.'),
              t('Des publications qui s\'effacent après 7 jours.'),
            ])
              Text(promesse, style: encre.copyWith(fontSize: 13)),
          Text(t('Scannez pour voir, sans rien installer.'),
              textAlign: TextAlign.center,
              style: encre.copyWith(fontSize: 11, fontStyle: FontStyle.italic)),
        ],
      ),
    );
  }
}
