plugins {
    alias(libs.plugins.android.application)
}

android {
    namespace = "jr.brian.faceship"
    compileSdk = 36

    defaultConfig {
        applicationId = "jr.brian.faceship"
        minSdk = 31
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0-spike"
        ndk { abiFilters += "arm64-v8a" }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Spike builds are debug-signed; a release key comes with real releases.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    packaging {
        // libadrenotools installs its hooks from the app's library folder, so the libraries
        // must be unpacked there.
        jniLibs { useLegacyPackaging = true }
    }
}

dependencies {
    // SDL's Java side (SDLActivity), fetched by fetch-sdl.sh.
    implementation(files("libs/sdl3.jar"))
}
