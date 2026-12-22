import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.ksp)
    alias(libs.plugins.hilt.android)
}

/**
 * Local release signing from the git-ignored android/keystore.properties (see
 * keystore.properties.example). CI signs with injected properties from repository secrets instead
 * (.github/workflows/build-release.yml). Without either, release builds are debug-signed.
 */
val keystoreProps = Properties().apply {
    rootProject.file("keystore.properties").takeIf { it.exists() }?.inputStream()?.use(::load)
}

// -Pfaceship.shared=true marks a build that leaves this machine, which must hold nothing from the
// game (CLAUDE.md hard rules): it leaves out the game's icon, refuses the game library and turns
// off the adb development extras.
val shared = providers.gradleProperty("faceship.shared").orNull.toBoolean()

android {
    namespace = "jr.brian.faceship"
    compileSdk = 36

    defaultConfig {
        applicationId = "jr.brian.faceship"
        minSdk = 33
        targetSdk = 36
        versionCode = 5
        versionName = "0.3.0"
        ndk { abiFilters += "arm64-v8a" }
        // Forwards the adb extras (args, driver, autostart) from the home screen to the game.
        buildConfigField("boolean", "DEV_EXTRAS", (!shared).toString())
    }

    val gameLibrary = file("src/main/jniLibs/arm64-v8a/libmain.so")
    if (shared && gameLibrary.exists()) {
        throw GradleException(
            "faceship.shared: $gameLibrary is built from your disc (game/code) and can't leave this machine",
        )
    }

    // The ship icon from the player's game files (make-icon.sh) in local builds; else the app's own
    // planet (res/mipmap-anydpi/ic_launcher_planet), which every shared build has.
    val gameIcon = file("icon-from-game")
    val useGameIcon = !shared && gameIcon.isDirectory
    if (useGameIcon) {
        sourceSets.getByName("main").res.srcDir(gameIcon)
    }
    defaultConfig.manifestPlaceholders["appIcon"] =
        if (useGameIcon) "@mipmap/ic_launcher" else "@mipmap/ic_launcher_planet"
    defaultConfig.manifestPlaceholders["appRoundIcon"] =
        if (useGameIcon) "@mipmap/ic_launcher" else "@mipmap/ic_launcher_planet_round"

    signingConfigs {
        keystoreProps.getProperty("storeFile")?.let { store ->
            create("release") {
                storeFile = file(store)
                storePassword = keystoreProps.getProperty("storePassword")
                    ?: keystoreProps.getProperty("storePasswordFile")?.let { file(it).readText().trim() }
                keyAlias = keystoreProps.getProperty("keyAlias")
                keyPassword = keystoreProps.getProperty("keyPassword") ?: storePassword
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Debug-signed without a keystore, for local builds; CI's injected signing wins over both.
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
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
