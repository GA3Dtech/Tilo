// Links that open the app (Android App Links): a Tilo point printed as
// `https://<viewer>/p/#pt1.…` opens the app directly when it is installed. The payload is
// read from the fragment whatever the host (docs/design/points-tilo.md §4, §6.2).
//
// The Android side (MainActivity.kt) hands over the launching link once, and later links
// through the `lien` call. No install referrer is used: after installing from a poster,
// the person scans it again, or the app offers once to read a copied code.

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

const _canal = MethodChannel('tilo/liens');

/// The latest link received while the app runs.
final ValueNotifier<String?> lienRecu = ValueNotifier(null);

bool _ecoute = false;

/// Starts listening to links arriving while the app is open.
void ecouterLiens() {
  if (_ecoute) return;
  _ecoute = true;
  _canal.setMethodCallHandler((appel) async {
    if (appel.method == 'lien') lienRecu.value = appel.arguments as String?;
  });
}

/// The link that launched the app, once (then `null`).
Future<String?> lienInitial() async {
  try {
    return await _canal.invokeMethod<String>('lienInitial');
  } catch (_) {
    // Not on Android, or no link.
    return null;
  }
}
