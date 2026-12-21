package jr.brian.faceship.mods

import java.io.File

/**
 * The game's mods: the folders in its mods folder and the enabled list it reads when it starts.
 * Every call runs off the main thread and reports failure as a [Result] (a [ModBridgeException]
 * carries the Rust side's English message).
 */
interface ModRepository {

    suspend fun listMods(): Result<List<ModInfo>>

    /** Folder names in load order. */
    suspend fun enabledMods(): Result<List<String>>

    /** Turns on [mods] (folder names, the first winning where two replace the same file). */
    suspend fun setEnabledMods(mods: List<String>): Result<Unit>

    /**
     * Installs [archive] (a zip, 7z or rar) as mods named after [displayName]. With [update] (see
     * [InstalledMods.updateOf]) the installed mod is replaced in place, keeping its load order
     * slot, on or off, and cover. The folders made.
     */
    suspend fun installArchive(archive: File, displayName: String, update: String? = null): Result<List<String>>

    /**
     * Installs the zip, 7z or rar the player picked through the system's file picker ([uri], a content URI).
     * Named after [displayName], else the picked file's name without its extension; a mod of
     * that name already there is updated in place. The folders made.
     */
    suspend fun installFromUri(uri: String, displayName: String? = null): Result<List<String>>
}
