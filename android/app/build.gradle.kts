import java.util.Properties

plugins {
    id("com.android.application")
}

// Release signing: android/key.properties (not in git) pointing at a local keystore.
val keyFile = rootProject.file("key.properties")
val key = Properties().apply { if (keyFile.exists()) keyFile.inputStream().use { load(it) } }

android {
    namespace = "com.erdevirlabs.doomscroll"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.erdevirlabs.doomscroll"
        minSdk = 26
        targetSdk = 36
        // 0.1.0 used codes up to 4001 (one per ABI).
        versionCode = 6200
        versionName = "0.4.1"
        // Updater test only: -PtestVersionCode=4999 -PtestVersionName=0.0.1 builds an "old" app.
        (findProperty("testVersionCode") as String?)?.let { versionCode = it.toInt() }
        (findProperty("testVersionName") as String?)?.let { versionName = it }
    }

    // github: APKs on GitHub that update themselves from there.
    // play: Google Play's own updates, reviews and the optional Supporter purchase.
    flavorDimensions += "shop"
    productFlavors {
        create("github") { dimension = "shop" }
        create("play") { dimension = "shop" }
    }

    splits {
        abi {
            // An app bundle holds every ABI and is split by Google Play.
            isEnable = !project.hasProperty("bundle")
            reset()
            include("arm64-v8a", "armeabi-v7a", "x86_64")
            isUniversalApk = false
        }
    }

    signingConfigs {
        create("release") {
            if (keyFile.exists()) {
                storeFile = file(key.getProperty("storeFile"))
                storePassword = key.getProperty("storePassword")
                keyAlias = key.getProperty("keyAlias")
                keyPassword = key.getProperty("keyPassword")
            }
        }
    }

    buildFeatures { buildConfig = true }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.getByName(if (keyFile.exists()) "release" else "debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("androidx.webkit:webkit:1.18.0")
    "playImplementation"("com.google.android.play:app-update:2.1.0")
    "playImplementation"("com.google.android.play:review:2.0.2")
    "playImplementation"("com.android.billingclient:billing:8.0.0")
}
