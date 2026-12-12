package ch.reseaulocal.reseau_local

import android.content.Intent
import android.net.Uri
import android.os.Build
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
        // The app itself (app/lib/mise_a_jour.dart): its version, its processor family, and
        // opening a download link in the browser (Android then offers to install the APK).
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "tilo/appli").setMethodCallHandler { appel, resultat ->
            when (appel.method) {
                "version" -> {
                    val info = packageManager.getPackageInfo(packageName, 0)
                    resultat.success(info.versionName)
                }
                "abi" -> resultat.success(Build.SUPPORTED_ABIS.firstOrNull() ?: "")
                "ouvrir" -> {
                    val url = appel.arguments as? String
                    if (url != null && url.startsWith("https://")) {
                        startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                        resultat.success(true)
                    } else {
                        resultat.success(false)
                    }
                }
                else -> resultat.notImplemented()
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.dataString?.let { canal?.invokeMethod("lien", it) }
    }
}
