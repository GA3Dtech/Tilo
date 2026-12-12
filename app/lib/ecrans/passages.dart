import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/passages.dart';
import 'corps_genre.dart' show dateCourte;

// Passage contacts (docs/design/points-tilo.md §7): strangers met through a Tilo point. Always
// labelled "you do not know this person", never with sponsorships; 10 messages a week each
// way, text only; erased after 30 days unless the two people meet in person.

/// Learns the network address of the community mailboxes my points and passage contacts use,
/// from their announcement (https, no redirect). Quiet on failure: sync falls back on contacts.
Future<void> apprendreBoites() async {
  final List<String> urls;
  try {
    urls = await boitesSansAdresse();
  } catch (_) {
    return;
  }
  for (final url in urls) {
    final client = HttpClient()
      ..connectionTimeout = const Duration(seconds: 10);
    try {
      final requete =
          await client.getUrl(Uri.parse(await urlAnnonceBoite(url: url)));
      requete.followRedirects = false;
      final reponse = await requete.close();
      if (reponse.statusCode == 200) {
        final corps = await reponse.transform(utf8.decoder).join();
        await enregistrerAnnonceBoite(url: url, json: corps);
      }
    } catch (_) {
      // Unreachable mailbox: try again later.
    } finally {
      client.close();
    }
  }
}

/// The text a passage line shows.
String texteMessagePassage(MessagePassageVue m) => switch (m.genre) {
      'vu' => tf('Vu ! {0}', [m.texte]),
      'vote' => tf('Vote : option {0}', [m.texte]),
      _ => m.texte,
    };

/// Asks for a short message (500 characters) in a dialog.
Future<String?> demanderTexte(BuildContext context, String titre) {
  final controle = TextEditingController();
  return showDialog<String>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(titre),
      content: Column(mainAxisSize: MainAxisSize.min, children: [
        TextField(
            controller: controle, maxLength: 500, maxLines: 4, autofocus: true),
        Text(
            t("Message scellé : seul l'auteur du point peut le lire. Il passe par un contact commun ou la boîte aux lettres du quartier."),
            style: Theme.of(context).textTheme.bodySmall),
      ]),
      actions: [
        TextButton(
            onPressed: () => Navigator.pop(context), child: Text(t('Annuler'))),
        FilledButton(
            onPressed: () => Navigator.pop(context, controle.text),
            child: Text(t('Envoyer'))),
      ],
    ),
  );
}

/// The warning shown on every passage screen.
class BandeauInconnu extends StatelessWidget {
  const BandeauInconnu({super.key});

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      color: theme.colorScheme.errorContainer,
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(t("Vous ne connaissez pas cette personne. Personne que vous connaissez ne s'en porte garant."),
              style: theme.textTheme.titleSmall
                  ?.copyWith(color: theme.colorScheme.onErrorContainer)),
          const SizedBox(height: 4),
          Text(t("Conseils : rencontrez-vous dans un lieu public, ne payez jamais d'avance. Tilo n'a pas de paiement et n'en aura jamais."),
              style: theme.textTheme.bodySmall
                  ?.copyWith(color: theme.colorScheme.onErrorContainer)),
        ]),
      ),
    );
  }
}

/// List of my passage contacts.
class Passages extends StatefulWidget {
  const Passages({super.key});

  @override
  State<Passages> createState() => _PassagesState();
}

class _PassagesState extends State<Passages> {
  List<PassageVue> _liste = [];

  @override
  void initState() {
    super.initState();
    _charger();
  }

  Future<void> _charger() async {
    try {
      final l = await passages();
      if (mounted) setState(() => _liste = l);
    } catch (_) {
      // Node not ready yet.
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(t('Contacts de passage'))),
      body: RefreshIndicator(
        onRefresh: _charger,
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            const BandeauInconnu(),
            if (_liste.isEmpty)
              Padding(
                padding: const EdgeInsets.all(24),
                child: Text(
                    t('Aucun contact de passage. Ils apparaissent quand vous répondez à un point, ou quand on répond aux vôtres.'),
                    textAlign: TextAlign.center),
              ),
            for (final p in _liste)
              Card(
                child: ListTile(
                  leading: const Icon(Icons.person_outline),
                  title: Text(p.nom),
                  subtitle: Text(
                      '« ${p.titrePoint} » · ${tf('expire le {0}', [
                            dateCourte(p.expireLeMs)
                          ])}'
                      '${p.messages.isEmpty ? '' : '\n${texteMessagePassage(p.messages.last)}'}',
                      maxLines: 3,
                      overflow: TextOverflow.ellipsis),
                  onTap: () async {
                    await Navigator.of(context).push(MaterialPageRoute(
                        builder: (_) => ConversationPassage(passage: p)));
                    _charger();
                  },
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// One passage conversation.
class ConversationPassage extends StatefulWidget {
  const ConversationPassage({super.key, required this.passage});

  final PassageVue passage;

  @override
  State<ConversationPassage> createState() => _ConversationPassageState();
}

class _ConversationPassageState extends State<ConversationPassage> {
  late PassageVue _p = widget.passage;
  final _texte = TextEditingController();

  Future<void> _recharger() async {
    final l = await passages();
    final p = l.where((x) => x.cle == _p.cle);
    if (!mounted) return;
    if (p.isEmpty) {
      Navigator.pop(context);
    } else {
      setState(() => _p = p.first);
    }
  }

  Future<void> _envoyer() async {
    final messager = ScaffoldMessenger.of(context);
    final texte = _texte.text.trim();
    if (texte.isEmpty) return;
    try {
      await ecrirePassage(cleHex: _p.cle, texte: texte);
      _texte.clear();
      await _recharger();
    } catch (e) {
      messager.showSnackBar(SnackBar(content: Text('$e')));
    }
  }

  Future<void> _terminer() async {
    final oui = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(t('Terminer ce contact de passage ?')),
        content: Text(t(
            'La conversation est effacée et cette clé est masquée : ses messages ne vous arriveront plus.')),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: Text(t('Annuler'))),
          FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(t('Terminer'))),
        ],
      ),
    );
    if (oui == true) {
      await terminerPassage(cleHex: _p.cle);
      if (mounted) Navigator.pop(context);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final p = _p;
    return Scaffold(
      appBar: AppBar(
        title: Text(p.nom),
        actions: [
          IconButton(
              tooltip: t('Terminer'),
              icon: const Icon(Icons.block),
              onPressed: _terminer),
        ],
      ),
      body: Column(children: [
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(16),
            children: [
              const BandeauInconnu(),
              Text(tf('À propos de « {0} »', [p.titrePoint]),
                  style: theme.textTheme.titleSmall),
              if (p.connuVia != null)
                Text(tf('Message porté par {0}, qui connaît cette personne.',
                    [p.connuVia])),
              Text(
                  t('Rencontrez-vous en vrai pour en faire un vrai contact ; sinon tout s\'efface après 30 jours.'),
                  style: theme.textTheme.bodySmall),
              const SizedBox(height: 12),
              for (final m in p.messages)
                Align(
                  alignment:
                      m.deMoi ? Alignment.centerRight : Alignment.centerLeft,
                  child: Card(
                    color: m.deMoi
                        ? theme.colorScheme.primaryContainer
                        : theme.colorScheme.surfaceContainerHighest,
                    child: Padding(
                      padding: const EdgeInsets.all(10),
                      // Plain text: links are never made clickable here.
                      child: Text(texteMessagePassage(m)),
                    ),
                  ),
                ),
            ],
          ),
        ),
        SafeArea(
          child: Padding(
            padding: const EdgeInsets.all(8),
            child: Row(children: [
              Expanded(
                child: TextField(
                  controller: _texte,
                  maxLength: 500,
                  enabled: p.restants > 0,
                  decoration: InputDecoration(
                      hintText: tf(
                          '{0} messages encore cette semaine', [p.restants])),
                ),
              ),
              IconButton(
                  icon: const Icon(Icons.send),
                  onPressed: p.restants > 0 ? _envoyer : null),
            ]),
          ),
        ),
      ]),
    );
  }
}
