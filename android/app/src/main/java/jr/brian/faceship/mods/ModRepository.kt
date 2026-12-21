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

    /** Installs [archive] (a zip or 7z) as mods named after [displayName]. The folders made. */
    suspend fun installArchive(archive: File, displayName: String): Result<List<String>>

    /**
     * Installs the zip or 7z the player picked through the system's file picker ([uri], a content URI).
     * Named after [displayName], else the picked file's name without its extension. The folders
     * made.
     */
    suspend fun installFromUri(uri: String, displayName: String? = null): Result<List<String>>
}
