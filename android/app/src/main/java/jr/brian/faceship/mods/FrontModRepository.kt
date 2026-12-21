package jr.brian.faceship.mods

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.net.toUri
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
 * The mods folder and the enabled list in settings.toml, both beside the game's own
 * (`sb4-recomp/`), read and written by the Rust side ([FrontBridge]) so the desktop launcher's
 * checks apply.
 */
@Singleton
class FrontModRepository @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : ModRepository {
    // Installs and settings writes one at a time.
    private val mutex = Mutex()

    /** The folder GameActivity hands the game as `--android-home`. */
    private val home: File
        get() = context.getExternalFilesDir(null) ?: context.filesDir

    val settingsFile: File
        get() = File(File(home, SETTINGS_DIR), SETTINGS_FILE)

    val modsDir: File
        get() = File(File(home, SETTINGS_DIR), MODS_DIR)

    override suspend fun listMods(): Result<List<ModInfo>> = bridge {
        val mods = answer(FrontBridge.listMods(modsDir.path)).getJSONArray(KEY_MODS)
        List(mods.length()) { i ->
            val mod = mods.getJSONObject(i)
            ModInfo(name = mod.getString(KEY_NAME), xmls = mod.getJSONArray(KEY_XMLS).strings())
        }
    }

    override suspend fun enabledMods(): Result<List<String>> = bridge {
        answer(FrontBridge.enabledMods(settingsFile.path)).getJSONArray(KEY_MODS).strings()
    }

    override suspend fun setEnabledMods(mods: List<String>): Result<Unit> = bridge {
        answer(FrontBridge.setEnabledMods(settingsFile.path, JSONArray(mods).toString()))
        Unit
    }

    override suspend fun installArchive(archive: File, displayName: String, update: String?): Result<List<String>> = bridge {
        modsDir.mkdirs()
        answer(FrontBridge.installArchive(archive.path, displayName, modsDir.path, update.orEmpty()))
            .getJSONArray(KEY_INSTALLED)
            .strings()
    }

    /**
     * Copied to the cache first (the Rust side reads files, not content URIs), and the copy
     * removed after.
     */
    override suspend fun installFromUri(uri: String, displayName: String?): Result<List<String>> =
        withContext(Dispatchers.IO) {
            val picked = uri.toUri()
            val name = displayName ?: pickedName(picked)
            val copy = File(context.cacheDir, "$IMPORT_PREFIX${System.nanoTime()}$IMPORT_SUFFIX")
            try {
                runCatching {
                    val input = context.contentResolver.openInputStream(picked)
                        ?: throw ModBridgeException("the picked file could not be opened")
                    input.use { from -> copy.outputStream().use { to -> from.copyTo(to) } }
                }.fold(
                    onSuccess = { installArchive(copy, name, update = name) },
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
        const val IMPORT_SUFFIX = ".archive"
        const val DEFAULT_NAME = "mod"
        const val KEY_ERROR = "error"
        const val KEY_MODS = "mods"
        const val KEY_NAME = "name"
        const val KEY_XMLS = "xmls"
        const val KEY_INSTALLED = "installed"
    }
}
