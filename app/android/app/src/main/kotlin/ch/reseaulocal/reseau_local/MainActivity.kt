package ch.reseaulocal.reseau_local

import android.content.Intent
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

// Hands Tilo point links (Android App Links, https://…/p/#pt1.…) over to Flutter
// (app/lib/liens.dart): the launching link once, later links as they arrive.
class MainActivity : FlutterActivity() {
    private var canal: MethodChannel? = null
    private var lienInitial: String? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        lienInitial = intent?.dataString
        canal = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "tilo/liens").also {
            it.setMethodCallHandler { appel, resultat ->
                if (appel.method == "lienInitial") {
                    resultat.success(lienInitial)
                    lienInitial = null
                } else {
                    resultat.notImplemented()
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.dataString?.let { canal?.invokeMethod("lien", it) }
    }
}
