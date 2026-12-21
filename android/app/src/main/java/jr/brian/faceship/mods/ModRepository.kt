package jr.brian.faceship.mods

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * The game's mods: the mods folder and the enabled list in its settings.toml, both beside the
 * game's own (`sb4-recomp/`), read and written by the Rust side ([FrontBridge]) so the desktop
 * launcher's checks apply. The game reads the list when it starts.
 */
@Singleton
class ModRepository @Inject constructor(
    @param:ApplicationContext private val context: Context,
) {
    // Installs and settings writes one at a time.
    private val mutex = Mutex()

    /** The folder GameActivity hands the game as `--android-home`. */
    private val home: File
        get() = context.getExternalFilesDir(null) ?: context.filesDir

    val settingsFile: File
        get() = File(File(home, SETTINGS_DIR), SETTINGS_FILE)

    val modsDir: File
        get() = File(File(home, SETTINGS_DIR), MODS_DIR)

    suspend fun listMods(): Result<List<ModInfo>> = bridge {
        val mods = answer(FrontBridge.listMods(modsDir.path)).getJSONArray(KEY_MODS)
        List(mods.length()) { i ->
            val mod = mods.getJSONObject(i)
            ModInfo(name = mod.getString(KEY_NAME), xmls = mod.getJSONArray(KEY_XMLS).strings())
        }
    }

    suspend fun enabledMods(): Result<List<String>> = bridge {
        answer(FrontBridge.enabledMods(settingsFile.path)).getJSONArray(KEY_MODS).strings()
    }

    /** Turns on [mods] (folder names, the first winning where two replace the same file). */
    suspend fun setEnabledMods(mods: List<String>): Result<Unit> = bridge {
        answer(FrontBridge.setEnabledMods(settingsFile.path, JSONArray(mods).toString()))
        Unit
    }

    /** Installs the zip [zip] as mods named after [displayName]. The folders made. */
    suspend fun installZip(zip: File, displayName: String): Result<List<String>> = bridge {
        modsDir.mkdirs()
        answer(FrontBridge.installZip(zip.path, displayName, modsDir.path))
            .getJSONArray(KEY_INSTALLED)
            .strings()
    }

    /**
     * Installs the zip the player picked through the system's file picker: copied to the cache
     * (the Rust side reads files, not content URIs), installed, and the copy removed. Named
     * after [displayName], else the picked file's name without its extension.
     */
    suspend fun installFromUri(uri: Uri, displayName: String? = null): Result<List<String>> =
        withContext(Dispatchers.IO) {
            val name = displayName ?: pickedName(uri)
            val copy = File(context.cacheDir, "$IMPORT_PREFIX${System.nanoTime()}$IMPORT_SUFFIX")
            try {
                runCatching {
                    val input = context.contentResolver.openInputStream(uri)
                        ?: throw ModBridgeException("the picked file could not be opened")
                    input.use { from -> copy.outputStream().use { to -> from.copyTo(to) } }
                }.fold(
                    onSuccess = { installZip(copy, name) },
                    onFailure = { Result.failure(it) },
                )
            } finally {
                copy.delete()
            }
        }

    private fun pickedName(uri: Uri): String {
        val shown = context.contentResolver
            .query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null }
        return shown?.substringBeforeLast('.')?.takeIf { it.isNotBlank() } ?: DEFAULT_NAME
    }

    private suspend fun <T> bridge(work: () -> T): Result<T> = withContext(Dispatchers.IO) {
        mutex.withLock { runCatching(work) }
    }

    /** The Rust side's answer, or its error as a [ModBridgeException]. */
    private fun answer(raw: String?): JSONObject {
        val json = runCatching { JSONObject(raw ?: throw ModBridgeException("no answer")) }
            .getOrElse { throw ModBridgeException("unreadable answer", it) }
        if (json.has(KEY_ERROR)) throw ModBridgeException(json.getString(KEY_ERROR))
        return json
    }

    private fun JSONArray.strings(): List<String> = List(length()) { getString(it) }

    private companion object {
        const val SETTINGS_DIR = "sb4-recomp"
        const val SETTINGS_FILE = "settings.toml"
        const val MODS_DIR = "mods"
        const val IMPORT_PREFIX = "mod-import-"
        const val IMPORT_SUFFIX = ".zip"
        const val DEFAULT_NAME = "mod"
        const val KEY_ERROR = "error"
        const val KEY_MODS = "mods"
        const val KEY_NAME = "name"
        const val KEY_XMLS = "xmls"
        const val KEY_INSTALLED = "installed"
    }
}
