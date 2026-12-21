package jr.brian.faceship.driver

import java.io.File
import java.io.IOException

/** The rules for trusting a driver package's meta.json and the library name it gives. */
object DriverLibraryFiles {

    const val META_MAX_BYTES = 64 * 1024L
    private const val NAME_MAX_LENGTH = 128
    private const val LIBRARY_SUFFIX = ".so"
    private val NAME_PATTERN = Regex("[A-Za-z0-9_+-][A-Za-z0-9._+-]*")

    /** A plain file name ending in .so: no folders, nothing hidden, nothing unusual. */
    @JvmStatic
    fun isPlainLibraryName(name: String?): Boolean =
        name != null &&
            name.length in (LIBRARY_SUFFIX.length + 1)..NAME_MAX_LENGTH &&
            name.endsWith(LIBRARY_SUFFIX) &&
            NAME_PATTERN.matches(name)

    /** [name] in [dir], or null when the name isn't plain or its real path lands outside [dir]. */
    @JvmStatic
    @Throws(IOException::class)
    fun inside(dir: File, name: String?): File? {
        if (!isPlainLibraryName(name)) return null
        val file = File(dir, name!!)
        return if (file.canonicalFile.parentFile == dir.canonicalFile) file else null
    }
}
