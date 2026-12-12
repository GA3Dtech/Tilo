import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../i18n.dart';
import '../src/rust/api/reseau.dart';

/// Direct messages: one conversation per contact, most recent first.
class Messages extends StatefulWidget {
  const Messages({super.key, required this.lus});

  /// Called when unread counts may have changed (to update the badge).
  final VoidCallback lus;

  @override
  State<Messages> createState() => _MessagesState();
}

class _MessagesState extends State<Messages> {
  List<ConversationVue> _liste = [];
  Timer? _minuteur;

  @override
  void initState() {
    super.initState();
    _charger();
    _minuteur = Timer.periodic(const Duration(seconds: 15), (_) => _charger());
  }

  @override
  void dispose() {
    _minuteur?.cancel();
    super.dispose();
  }

  Future<void> _charger() async {
    final liste = await conversations();
    if (mounted) setState(() => _liste = liste);
  }

  Future<void> _synchroniser() async {
    try {
      await synchroniser();
    } catch (_) {
      // Offline: the local list is still shown.
    }
    await _charger();
    widget.lus();
  }

  Future<void> _ouvrir(ConversationVue c) async {
    await Navigator.of(context).push(MaterialPageRoute(
        builder: (_) => EcranConversation(cle: c.cle, nom: c.nom)));
    await _charger();
    widget.lus();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(t('Messages'))),
      body: RefreshIndicator(
        onRefresh: _synchroniser,
        child: _liste.isEmpty
            ? ListView(children: [
                Padding(
                  padding: const EdgeInsets.all(32),
                  child: Text(
                      t('Pas encore de contacts : ajoutez des proches depuis l\'onglet Réseau pour leur écrire.'),
                      textAlign: TextAlign.center),
                ),
              ])
            : ListView.separated(
                itemCount: _liste.length,
                separatorBuilder: (_, __) => const Divider(height: 1),
                itemBuilder: (_, i) {
                  final c = _liste[i];
                  return ListTile(
                    leading: CircleAvatar(
                        child: Text(c.nom.characters.first.toUpperCase())),
                    title: Text(c.nom,
                        style: c.nonLus > 0
                            ? const TextStyle(fontWeight: FontWeight.w700)
                            : null),
                    subtitle: Text(c.dernier ?? t('Aucun message'),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: c.dernier == null
                            ? TextStyle(
                                fontStyle: FontStyle.italic,
                                color: theme.colorScheme.onSurfaceVariant)
                            : null),
                    trailing:
                        c.nonLus > 0 ? Badge(label: Text('${c.nonLus}')) : null,
                    onTap: () => _ouvrir(c),
                  );
                },
              ),
      ),
    );
  }
}

/// One conversation: messages, and a field to write.
class EcranConversation extends StatefulWidget {
  const EcranConversation({super.key, required this.cle, required this.nom});

  /// Contact's full key (hex).
  final String cle;
  final String nom;

  @override
  State<EcranConversation> createState() => _EcranConversationState();
}

class _EcranConversationState extends State<EcranConversation> {
  final _champ = TextEditingController();
  final _defilement = ScrollController();
  List<MessageVue> _messages = [];
  Timer? _minuteur;
  bool _envoi = false;

  @override
  void initState() {
    super.initState();
    _charger();
    _minuteur = Timer.periodic(const Duration(seconds: 10), (_) => _charger());
  }

  @override
  void dispose() {
    _minuteur?.cancel();
    _champ.dispose();
    _defilement.dispose();
    super.dispose();
  }

  Future<void> _charger() async {
    final liste = await conversation(cle: widget.cle);
    if (!mounted) return;
    final nouveaux = liste.length != _messages.length;
    setState(() => _messages = liste);
    if (nouveaux) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (_defilement.hasClients) {
          _defilement.jumpTo(_defilement.position.maxScrollExtent);
        }
      });
    }
  }

  Future<void> _envoyer() async {
    final texte = _champ.text.trim();
    if (texte.isEmpty) return;
    setState(() => _envoi = true);
    try {
      await envoyerMessage(cle: widget.cle, texte: texte);
      _champ.clear();
      await _charger();
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text('$e')));
      }
    } finally {
      if (mounted) setState(() => _envoi = false);
    }
  }

  String _heure(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    final hm =
        '${d.hour.toString().padLeft(2, '0')}:${d.minute.toString().padLeft(2, '0')}';
    final maintenant = DateTime.now();
    if (d.year == maintenant.year &&
        d.month == maintenant.month &&
        d.day == maintenant.day) {
      return hm;
    }
    return '${d.day}.${d.month}. $hm';
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(widget.nom)),
      body: Column(
        children: [
          Expanded(
            child: _messages.isEmpty
                ? Center(
                    child: Padding(
                      padding: const EdgeInsets.all(32),
                      child: Text(
                          t(
                              'Les messages partent à la prochaine synchronisation avec cette personne.'),
                          textAlign: TextAlign.center,
                          style: TextStyle(
                              color: theme.colorScheme.onSurfaceVariant)),
                    ),
                  )
                : ListView.builder(
                    controller: _defilement,
                    padding: const EdgeInsets.all(12),
                    itemCount: _messages.length,
                    itemBuilder: (_, i) {
                      final m = _messages[i];
                      return Align(
                        alignment: m.deMoi
                            ? Alignment.centerRight
                            : Alignment.centerLeft,
                        child: Container(
                          constraints: BoxConstraints(
                              maxWidth:
                                  MediaQuery.of(context).size.width * 0.78),
                          margin: const EdgeInsets.symmetric(vertical: 3),
                          padding: const EdgeInsets.symmetric(
                              horizontal: 12, vertical: 8),
                          decoration: BoxDecoration(
                            color: m.deMoi
                                ? theme.colorScheme.primaryContainer
                                : theme.colorScheme.surfaceContainerHighest,
                            borderRadius: BorderRadius.circular(14),
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(m.texte),
                              const SizedBox(height: 2),
                              Text(_heure(m.horodatageMs.toInt()),
                                  style: theme.textTheme.labelSmall?.copyWith(
                                      color:
                                          theme.colorScheme.onSurfaceVariant)),
                            ],
                          ),
                        ),
                      );
                    },
                  ),
          ),
          SafeArea(
            top: false,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(12, 4, 8, 8),
              child: Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _champ,
                      minLines: 1,
                      maxLines: 4,
                      textInputAction: TextInputAction.send,
                      onSubmitted: (_) => _envoyer(),
                      decoration: InputDecoration(
                        hintText: t('Votre message…'),
                        border: const OutlineInputBorder(),
                        isDense: true,
                      ),
                    ),
                  ),
                  IconButton(
                    tooltip: t('Envoyer'),
                    icon: const Icon(Icons.send),
                    onPressed: _envoi ? null : _envoyer,
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}
