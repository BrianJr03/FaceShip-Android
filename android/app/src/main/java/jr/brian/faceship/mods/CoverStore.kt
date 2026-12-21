package jr.brian.faceship.mods

import java.io.File
import org.json.JSONObject

/**
 * Mod covers in the app's own files ([dir], never the mods folder the game reads): `<mod>.jpg`
 * when there is a picture, and `<mod>.json` with the GameBanana mod id (null when none was
 * found), which also marks the mod as looked up so a failed lookup isn't repeated. Not thread
 * safe; [GbCoverRepository] calls it one at a time.
 */
class CoverStore(private val dir: File) {

    /**
     * The cover of [mod] as a `file://` URL, or null when it has none. The URL names the file's
     * last change, so a cover saved again (an update) is a new image cache key and shows at once.
     */
    fun cover(mod: String): String? =
        image(mod)?.takeIf { it.isFile }?.let { FILE_SCHEME + it.absolutePath + VERSION + it.lastModified() }

    /** Whether [mod] has no cover and was never looked up. */
    fun needsLookup(mod: String): Boolean = safe(mod) && image(mod)?.isFile != true && info(mod)?.isFile != true

    /** Saves [image] (when given) as the cover of [mod] from GameBanana mod [modId]. */
    fun save(mod: String, modId: Long?, image: ByteArray?) {
        val target = image(mod) ?: return
        dir.mkdirs()
        if (image != null) {
            val partial = File(dir, target.name + PARTIAL)
            partial.writeBytes(image)
            if (!partial.renameTo(target)) partial.delete()
        }
        info(mod)?.writeText(JSONObject().put(KEY_ID, modId ?: JSONObject.NULL).toString())
    }

    /** The GameBanana mod id saved for [mod], if any. */
    fun modId(mod: String): Long? {
        val file = info(mod)?.takeIf { it.isFile } ?: return null
        val json = runCatching { JSONObject(file.readText()) }.getOrNull() ?: return null
        return if (json.isNull(KEY_ID)) null else json.optLong(KEY_ID)
    }

    /** Deletes the files of every mod not in [installed] (deleted from the mods folder). */
    fun prune(installed: Collection<String>) {
        val keep = installed.toSet()
        dir.listFiles()?.forEach { file ->
            val mod = file.name.removeSuffix(PARTIAL).substringBeforeLast('.')
            if (mod !in keep) file.delete()
        }
    }

    private fun image(mod: String): File? = if (safe(mod)) File(dir, mod + IMAGE) else null

    private fun info(mod: String): File? = if (safe(mod)) File(dir, mod + INFO) else null

    // Folder names come from the mods folder; anything that could leave [dir] is skipped.
    private fun safe(mod: String): Boolean =
        mod.isNotBlank() && mod != "." && mod != ".." && '/' !in mod && '\\' !in mod

    private companion object {
        const val IMAGE = ".jpg"
        const val INFO = ".json"
        const val PARTIAL = ".part"
        const val KEY_ID = "gamebananaId"
        const val FILE_SCHEME = "file://"

        // Coil reads the file from the path alone; the query only changes the cache key.
        const val VERSION = "?v="
    }
}
