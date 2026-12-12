import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:reseau_local/ecrans/rue_dessin.dart';

void main() {
  testWidgets('the drawn street lays out its houses, name and shop window',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(900, 640));
    await tester.pumpWidget(MaterialApp(
      home: Scaffold(
        body: Column(children: [
          const InterieurBoutique(nom: 'Anna Muster'),
          Ciel(
              child: SizedBox(
            height: 420,
            child: ListView(scrollDirection: Axis.horizontal, children: [
              const TeteDeRue(hauteur: 420),
              for (final cle in ['a1', 'b2', 'c3'])
                Maison(
                    cle: cle,
                    nom: 'Nom $cle',
                    hauteur: 420,
                    vitrine: Container(color: const Color(0x5500AA00))),
            ]),
          )),
          const Pave(),
        ]),
      ),
    ));
    await tester.runAsync(() => Future.delayed(const Duration(seconds: 1)));
    await tester.pumpAndSettle();
    expect(find.text('Nom a1'), findsOneWidget);
    expect(find.text('Anna Muster'), findsOneWidget);
    if (const bool.fromEnvironment('APERCU')) {
      await expectLater(
          find.byType(Scaffold), matchesGoldenFile('apercu_rue.png'));
    }
  });
}
