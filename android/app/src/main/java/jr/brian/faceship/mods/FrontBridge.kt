package jr.brian.faceship.mods

/**
 * JNI to libfaceship_front.so (android/front, the desktop launcher's mod code). Loaded in the
 * main process only, and never loads the game's libmain. Every call answers JSON, with
 * `{"error": "..."}` when it fails; call off the main thread (through [ModRepository]).
 */
internal object FrontBridge {

    init {
        System.loadLibrary("faceship_front")
    }

    /** `{"mods": [{"name": "...", "xmls": ["..."]}]}` */
    @JvmStatic
    external fun listMods(modsDir: String): String?

    /** `{"mods": ["..."]}`, from `game.mods` of the settings file. */
    @JvmStatic
    external fun enabledMods(settingsFile: String): String?

    /** [modsJson] is a JSON array of folder names. `{"ok": true}` */
    @JvmStatic
    external fun setEnabledMods(settingsFile: String, modsJson: String): String?

    /** `{"installed": ["..."]}`: the folders made in [modsDir]. Zips only. */
    @JvmStatic
    external fun installZip(zipPath: String, displayName: String, modsDir: String): String?
}
