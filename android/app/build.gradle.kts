import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.ksp)
    alias(libs.plugins.hilt.android)
}

android {
    namespace = "jr.brian.faceship"
    compileSdk = 36

    defaultConfig {
        applicationId = "jr.brian.faceship"
        minSdk = 33
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0-spike"
        ndk { abiFilters += "arm64-v8a" }
        // Forwards the adb extras (args, driver, autostart) from the home screen to the game.
        // Turn off for builds that leave this machine.
        buildConfigField("boolean", "DEV_EXTRAS", "true")
    }

    // -Pfaceship.shared=true marks a build that leaves this machine, which must hold nothing from
    // the game (CLAUDE.md hard rules): it leaves out the game's icon and refuses the game library.
    val shared = providers.gradleProperty("faceship.shared").orNull.toBoolean()
    val gameLibrary = file("src/main/jniLibs/arm64-v8a/libmain.so")
    if (shared && gameLibrary.exists()) {
        throw GradleException(
            "faceship.shared: $gameLibrary is built from your disc (game/code) and can't leave this machine",
        )
    }

    // The ship icon from the player's game files (make-icon.sh) in local builds; else Android's
    // default icon.
    val gameIcon = file("icon-from-game")
    val useGameIcon = !shared && gameIcon.isDirectory
    if (useGameIcon) {
        sourceSets.getByName("main").res.srcDir(gameIcon)
    }
    defaultConfig.manifestPlaceholders["appIcon"] =
        if (useGameIcon) "@mipmap/ic_launcher" else "@android:drawable/sym_def_app_icon"

    buildTypes {
        release {
            isMinifyEnabled = false
            // Spike builds are debug-signed; a release key comes with real releases.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        // libadrenotools installs its hooks from the app's library folder, so the libraries
        // must be unpacked there.
        jniLibs { useLegacyPackaging = true }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    val composeBom = platform(libs.androidx.compose.bom)

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(composeBom)
    implementation(libs.androidx.ui)
    implementation(libs.androidx.ui.tooling.preview)
    implementation(libs.androidx.material3)
    debugImplementation(libs.androidx.ui.tooling)

    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel)
    implementation(libs.kotlinx.coroutines.android)

    // GameBanana thumbnails and screenshots (browse/GbImages.kt keeps it to GameBanana's image host).
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)

    implementation(libs.hilt.android)
    ksp(libs.hilt.compiler)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    // The real org.json for unit tests: android.jar's is stubs that throw.
    testImplementation(libs.org.json)

    // SDL's Java side (SDLActivity), fetched by fetch-sdl.sh.
    implementation(files("libs/sdl3.jar"))
}
