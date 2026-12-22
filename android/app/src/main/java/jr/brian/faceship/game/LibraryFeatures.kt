package jr.brian.faceship.game

import android.content.Context
import java.io.File
import java.io.IOException

/**
 * Features a game library may have without a new contract: each is a symbol it exports, which an
 * older library lacks and harmlessly ignores. The answer is remembered per library file (by path,
 * size and time, as [GameLibrary] does for the contract), so its symbol table is read once.
 */
object LibraryFeatures {
    /** Exported by a library that reads `SB4_CHEATS` (`game/app/src/android.rs`). */
    const val CHEATS_SYMBOL = "faceship_feature_cheats"
    private const val CHEATS_CHECKED = "feature-cheats-checked"
    private const val YES = "1"
    private const val NO = "0"

    fun cheatsMarker(context: Context): File = File(GameLibrary.dir(context), CHEATS_CHECKED)

    /** Whether the active game library runs cheats; null when there is no usable one or it can't be read. */
    fun cheats(context: Context): Boolean? {
        val ready = GameLibrary.status(context) as? GameLibraryStatus.Ready ?: return null
        return exports(ready.file, CHEATS_SYMBOL, cheatsMarker(context))
    }

    /** For the game process: false only when [library] is known to lack [CHEATS_SYMBOL]. */
    @JvmStatic
    fun runsCheats(context: Context, library: File): Boolean = exports(library, CHEATS_SYMBOL, cheatsMarker(context)) != false

    /**
     * Whether [library] exports [symbol], from [marker] when it names this file, else from the
     * symbol table (then written to [marker]). Null when the library can't be read.
     */
    fun exports(library: File, symbol: String, marker: File?): Boolean? {
        val key = GameLibrary.stamp(library) + "\n" + symbol + "\n"
        val remembered = marker?.let(::readOrNull)
        if (remembered != null && remembered.startsWith(key)) {
            when (remembered.removePrefix(key)) {
                YES -> return true
                NO -> return false
            }
        }
        val found = try {
            ElfExports.defines(library, symbol)
        } catch (e: IOException) {
            return null
        }
        if (marker != null) {
            try {
                marker.parentFile?.mkdirs()
                marker.writeText(key + if (found) YES else NO)
            } catch (e: IOException) {
                // Only a cache: the next check reads the symbol table again.
            }
        }
        return found
    }

    private fun readOrNull(file: File): String? = try {
        if (file.isFile) file.readText() else null
    } catch (e: IOException) {
        null
    }
}
