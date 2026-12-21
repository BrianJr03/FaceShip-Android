package jr.brian.faceship.driver

import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.security.MessageDigest

/**
 * Checks a driver package's library name and keeps an up-to-date private copy of the library,
 * since a library can't be loaded from shared storage. The private folder belongs to this alone:
 * anything else in it is removed.
 */
object DriverLibraryFiles {

    const val META_MAX_BYTES = 64 * 1024L
    private const val NAME_MAX_LENGTH = 128
    private const val LIBRARY_SUFFIX = ".so"
    private const val HASH_SUFFIX = ".sha256"
    private const val PARTIAL_SUFFIX = ".partial"
    private const val SHA_256 = "SHA-256"
    private const val BUFFER_BYTES = 64 * 1024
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

    /**
     * Copies library [name] from [sourceDir] into [privateDir] unless the private copy already has
     * the same contents, and returns the private copy. Null when the name is unsafe or the source
     * isn't a file. The copy is written beside the target and renamed into place, so a half-copied
     * library is never loaded.
     */
    @JvmStatic
    @Throws(IOException::class)
    fun install(sourceDir: File, name: String?, privateDir: File): File? {
        val source = inside(sourceDir, name) ?: return null
        val target = inside(privateDir, name) ?: return null
        if (!source.isFile) return null
        if (!privateDir.isDirectory && !privateDir.mkdirs()) throw IOException("can't create $privateDir")
        val hashFile = File(privateDir, name + HASH_SUFFIX)
        removeOthers(privateDir, setOf(target.name, hashFile.name))
        val sourceHash = sha256(source)
        if (target.isFile && hashFile.isFile && hashFile.readText().trim() == sourceHash) return target
        val partial = File(privateDir, name + PARTIAL_SUFFIX)
        try {
            val copiedHash = copyHashing(source, partial)
            if (copiedHash != sourceHash) throw IOException("$source changed while it was copied")
            hashFile.delete()
            if (!partial.renameTo(target)) throw IOException("can't move $partial into place")
            hashFile.writeText(copiedHash)
        } finally {
            partial.delete()
        }
        return target
    }

    @JvmStatic
    @Throws(IOException::class)
    fun sha256(file: File): String {
        val digest = MessageDigest.getInstance(SHA_256)
        FileInputStream(file).use { input ->
            val buffer = ByteArray(BUFFER_BYTES)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                digest.update(buffer, 0, read)
            }
        }
        return digest.digest().toHex()
    }

    private fun copyHashing(from: File, to: File): String {
        val digest = MessageDigest.getInstance(SHA_256)
        FileInputStream(from).use { input ->
            FileOutputStream(to).use { out ->
                val buffer = ByteArray(BUFFER_BYTES)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    digest.update(buffer, 0, read)
                    out.write(buffer, 0, read)
                }
                out.fd.sync()
            }
        }
        return digest.digest().toHex()
    }

    private fun removeOthers(dir: File, keep: Set<String>) {
        dir.listFiles()?.forEach { if (it.name !in keep && it.isFile) it.delete() }
    }

    private fun ByteArray.toHex(): String = joinToString("") { "%02x".format(it) }
}
