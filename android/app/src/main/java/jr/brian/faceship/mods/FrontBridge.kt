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

    /**
     * `{"installed": ["..."]}`: the folders made in [modsDir]. A zip, 7z or rar, by its first
     * bytes. A non-empty [update] (a folder, or the name of a mod with several) is replaced in
     * place.
     */
    @JvmStatic
    external fun installArchive(archivePath: String, displayName: String, modsDir: String, update: String): String?

    /**
     * GameBanana's search for [query], or when it is blank the most downloaded mods (the newest
     * with [newest]); [page] is 1-based; only [category]'s mods when it is above 0.
     * `{"mods": [...], "total": n, "complete": bool}`, mods rated for adults left out.
     */
    @JvmStatic
    external fun gbSearch(query: String, page: Int, newest: Boolean, category: Long): String?

    /** `{"categories": [{"id", "name", "count"}]}`: the game's mod categories that have mods. */
    @JvmStatic
    external fun gbCategories(): String?

    /** A mod's page: description, screenshots, files (each `installable` or with a `blocker`). */
    @JvmStatic
    external fun gbDetails(modId: Long): String?

    /**
     * Whether file [fileId] is a Riivolution mod, by GameBanana's list of what its archive holds:
     * `{"riivolution": true | false | null}`, null when the list is empty.
     */
    @JvmStatic
    external fun gbRiivolution(fileId: Long): String?

    /**
     * Blocks until file [fileId] of mod [modId] is downloaded into [destDir] and its MD5 checked:
     * `{"path": "..."}`. Zip, 7z and rar archives from GameBanana's hosts only. Followed through
     * [gbProgress] and stopped through [gbCancel], both by [jobId].
     */
    @JvmStatic
    external fun gbDownload(jobId: Long, modId: Long, fileId: Long, destDir: String): String?

    /** `{"done": bytes, "total": bytes}`, zeros once the job is over. */
    @JvmStatic
    external fun gbProgress(jobId: Long): String?

    /** Stops the job; also before it starts. */
    @JvmStatic
    external fun gbCancel(jobId: Long)

    /**
     * A Dolphin game settings file (`[Gecko]`) or a Gecko code list, parsed:
     * `{"gameId": "..." | null, "codes": [{"name", "notes", "lines", "enabled", "unsupported"}]}`.
     * With the game's [mainDol] (empty when there is none), a code that writes into the game's
     * program is `"unsupported": "program"`.
     */
    @JvmStatic
    external fun parseCheats(text: String, mainDol: String): String?

    /**
     * A GCT file ([bytes], starting `00D0C0DE00D0C0DE`) as one code named [name], in the same
     * answer as [parseCheats] with `gameId` null, or `{"error": "not a GCT file"}`.
     */
    @JvmStatic
    external fun parseGct(bytes: ByteArray, name: String, mainDol: String): String?
}
