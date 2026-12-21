package jr.brian.faceship.themeart

import java.io.File
import org.json.JSONObject

/**
 * The built art under [home] (`noBackupFilesDir/theme-art`), in a folder for the cache layout
 * (`v1`): one folder per build, named by [newBuild], and `art.json` naming the current one with
 * the key it was built for. A build only becomes current once its pictures are all written, so a
 * cut-off build is never read. Not thread safe; [DeviceThemeArtRepository] calls it one at a time.
 */
internal class ThemeArtStore(private val home: File) {

    private val root = File(home, LAYOUT)

    /** What the current art was built for, and where its pictures are. */
    data class Saved(val key: String, val art: ThemeArt)

    fun load(): Saved? {
        val json = manifest() ?: return null
        val dir = currentDir(json) ?: return null
        val pieces = json.optJSONObject(KEY_PIECES) ?: return null
        val paths = ThemeArtPiece.entries.mapNotNull { piece ->
            pieces.optString(piece.key).takeIf(::safe)
                ?.let { File(dir, it) }
                ?.takeIf { it.isFile }
                ?.let { piece to it.absolutePath }
        }.toMap()
        if (paths.isEmpty()) return null
        return Saved(json.optString(KEY_KEY), ThemeArt.of(paths))
    }

    /** A new, empty folder for a build. */
    fun newBuild(): File {
        root.mkdirs()
        var n = System.currentTimeMillis()
        while (File(root, BUILD_PREFIX + n).exists()) n++
        return File(root, BUILD_PREFIX + n).also { it.mkdirs() }
    }

    /** Makes [dir]'s pictures ([files], by piece) the current art for [key], and drops older builds. */
    fun commit(dir: File, key: String, files: Map<ThemeArtPiece, File>): Saved {
        val pieces = JSONObject()
        files.forEach { (piece, file) -> pieces.put(piece.key, file.name) }
        val json = JSONObject().put(KEY_KEY, key).put(KEY_DIR, dir.name).put(KEY_PIECES, pieces)
        val partial = File(root, MANIFEST + PARTIAL)
        partial.writeText(json.toString())
        check(partial.renameTo(File(root, MANIFEST))) { "art.json not saved" }
        root.listFiles()?.filter { it.isDirectory && it.name != dir.name }?.forEach { it.deleteRecursively() }
        home.listFiles()?.filter { it.name != LAYOUT }?.forEach { it.deleteRecursively() }
        return Saved(key, ThemeArt.of(files.mapValues { it.value.absolutePath }))
    }

    /** Drops a build that never became current. */
    fun discard(dir: File) {
        if (dir.parentFile == root && dir != manifest()?.let(::currentDir)) dir.deleteRecursively()
    }

    /** The bytes every build takes, of every cache layout. */
    fun bytes(): Long = home.walkTopDown().filter { it.isFile }.sumOf { it.length() }

    /** Deletes every build, of every cache layout, and notes that the player cleared it. */
    fun clear() {
        home.deleteRecursively()
        // If the note can't be written, the next refresh builds the art again.
        runCatching { home.mkdirs() && File(home, CLEARED).createNewFile() }
    }

    /** True from [clear] until the next [commit]. */
    fun cleared(): Boolean = File(home, CLEARED).isFile

    private fun manifest(): JSONObject? {
        val file = File(root, MANIFEST).takeIf { it.isFile } ?: return null
        return runCatching { JSONObject(file.readText()) }.getOrNull()
    }

    private fun currentDir(json: JSONObject): File? = json.optString(KEY_DIR).takeIf(::safe)?.let { File(root, it) }

    // Names come from art.json; anything that could leave [root] is ignored.
    private fun safe(name: String): Boolean =
        name.isNotBlank() && name != "." && name != ".." && '/' !in name && '\\' !in name

    private companion object {
        const val LAYOUT = "v1"
        const val CLEARED = "cleared"
        const val MANIFEST = "art.json"
        const val PARTIAL = ".part"
        const val BUILD_PREFIX = "build-"
        const val KEY_KEY = "key"
        const val KEY_DIR = "dir"
        const val KEY_PIECES = "pieces"
    }
}
