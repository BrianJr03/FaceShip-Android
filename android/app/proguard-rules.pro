# R8 keep rules for release builds. Everything here is reached by name from native code, so R8
# can't see the use.

# JNI: the Rust libraries bind native methods by their Java_<package>_<class>_<method> symbol
# (android/front/src/lib.rs), so class and method names must stay. Kept whole: both are small.
-keepclasseswithmembernames,includedescriptorclasses class * {
    native <methods>;
}
-keep class jr.brian.faceship.mods.FrontBridge { *; }
-keep class jr.brian.faceship.themeart.ThemeArtBridge { *; }
-keep class jr.brian.faceship.disc.DiscBridge { *; }

# SDL: libSDL3.so registers natives on, and calls back into, org.libsdl.app classes by name.
# fetch-sdl.sh takes only classes.jar from SDL's AAR, so the AAR's consumer rules (proguard.txt)
# never reach this build. Those rules keep a hand-picked member list; the whole package is kept
# instead so a method SDL's native side reaches but the list misses can't be stripped.
-keep class org.libsdl.app.** { *; }
-keep interface org.libsdl.app.** { *; }

# SDLActivity calls the game activity's overrides (getLibraries, getMainSharedObject,
# getMainFunction, getArguments, loadLibraries...) and SDL's native side reaches the activity
# instance by name. All members kept so changes to how it loads the game stay covered.
-keep class jr.brian.faceship.GameActivity { *; }
