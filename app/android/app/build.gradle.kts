import java.util.Properties

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

// Release signing key, kept OUTSIDE the repository (see docs/PUBLICATION.md):
// ~/.config/tilo/key.properties (storeFile, storePassword, keyAlias, keyPassword), created by
// app/android/creer_cle_publication.sh. Without it, release builds fall back to the debug key
// (fine on one machine, but App Links and updates then only work for builds from that machine).
val proprietesCle = Properties().apply {
    val f = file(System.getProperty("user.home") + "/.config/tilo/key.properties")
    if (f.exists()) f.inputStream().use { load(it) }
}

android {
    namespace = "ch.reseaulocal.reseau_local"
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        // TODO: Specify your own unique Application ID (https://developer.android.com/studio/build/application-id.html).
        applicationId = "ch.reseaulocal.reseau_local"
        // You can update the following values to match your application needs.
        // For more information, see: https://flutter.dev/to/review-gradle-config.
        minSdk = flutter.minSdkVersion
        targetSdk = flutter.targetSdkVersion
        // Uses the version code from pubspec.yaml. When using split APKs, 1000 * ABI_VERSION
        // is added automatically by Flutter. (https://developer.android.com/studio/build/configure-apk-splits#configure-APK-versions)
        // You can force using the value of versionCode by specifying the `-P force-version-code-ignoring-abi=true`
        // flag during build.
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    signingConfigs {
        if (proprietesCle.getProperty("storeFile") != null) {
            create("publication") {
                storeFile = file(proprietesCle.getProperty("storeFile"))
                storePassword = proprietesCle.getProperty("storePassword")
                keyAlias = proprietesCle.getProperty("keyAlias")
                keyPassword = proprietesCle.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("publication") ?: signingConfigs.getByName("debug")
            // R8 shrinking/obfuscation broke the QR scanner in release builds (ML Kit / CameraX
            // reached through reflection: "Attempt to invoke virtual method 'f21 qz0.a(x5)' on a
            // null object reference"). The code size gain is not worth it for now.
            isMinifyEnabled = false
            isShrinkResources = false
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}
