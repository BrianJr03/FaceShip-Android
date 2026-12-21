package jr.brian.faceship.drivers

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.util.zip.ZipException
import java.util.zip.ZipInputStream
import jr.brian.faceship.driver.DriverLibraryFiles

/** Where a zip's meta.json sits: [prefix] is empty for the root, else `folder/`. */
class DriverZipMeta(val prefix: String, val bytes: ByteArray)

/** Caps on what a driver zip may make the app read, counted in bytes actually inflated. */
data class DriverZipLimits(
    val libraryBytes: Long = 64L * 1024 * 1024,
    val entries: Int = 1024,
    /** Everything one pass inflates, skipped entries included, so a zip bomb stops early. */
    val passBytes: Long = 512L * 1024 * 1024,
    val metaBytes: Long = DriverLibraryFiles.META_MAX_BYTES,
)

/**
 * Unpacks an AdrenoTools driver zip (meta.json and the library it names, at the root or inside
 * one top-level folder) into a folder [DriverStore.import] can read. Two passes over the stream:
 * the first checks every entry and finds meta.json, the second copies only the named library.
 * Nothing else is written, and only under names chosen here, so no entry can land outside the
 * folder; a symlink entry is written as a plain file, which then fails the meta.json or ELF check.
 */
object DriverZip {
    private const val BUFFER_BYTES = 64 * 1024
    private const val SEPARATOR = '/'
    private const val PARENT = ".."
    private val UNSAFE_CHARS = charArrayOf('\\', ':', '\u0000')

    /** Reads [open]'s zip twice and leaves meta.json and its library in [dir]. */
    @Throws(IOException::class)
    fun unpack(open: () -> InputStream, dir: File, limits: DriverZipLimits = DriverZipLimits()) {
        val found = open().use { findMeta(ZipInputStream(it.buffered()), limits) }
        if (!dir.isDirectory && !dir.mkdirs()) throw IOException("cannot make $dir")
        val metaFile = File(dir, DriverPackage.META)
        metaFile.writeBytes(found.bytes)
        val libraryName = DriverPackage.readMeta(metaFile).libraryName
        if (!DriverLibraryFiles.isPlainLibraryName(libraryName)) {
            problem(DriverPackageProblem.BadLibraryName, "not a plain library name: $libraryName")
        }
        open().use { input ->
            File(dir, libraryName).outputStream().use { output ->
                copyLibrary(ZipInputStream(input.buffered()), found.prefix + libraryName, output, limits)
            }
        }
    }

    /**
     * Checks every entry's name and finds meta.json: the root's, else the one in a single
     * top-level folder. Throws a [DriverPackageException] for each way the zip is unusable.
     */
    @Throws(IOException::class)
    fun findMeta(zip: ZipInputStream, limits: DriverZipLimits = DriverZipLimits()): DriverZipMeta {
        val names = HashSet<String>()
        val metas = LinkedHashMap<String, ByteArray>()
        val budget = Budget(limits)
        zipErrors {
            while (true) {
                val entry = zip.nextEntry ?: break
                val name = entry.name
                budget.entry()
                if (!isSafe(name)) problem(DriverPackageProblem.UnsafePath, "unsafe entry: $name")
                if (!names.add(name.trimEnd(SEPARATOR))) problem(DriverPackageProblem.UnsafePath, "entry twice: $name")
                val prefix = metaPrefix(name)
                if (entry.isDirectory || prefix == null) {
                    budget.drain(zip)
                } else {
                    val bytes = ByteArrayOutputStream()
                    budget.copy(zip, bytes, limits.metaBytes, DriverPackageProblem.UnreadableMeta)
                    metas[prefix] = bytes.toByteArray()
                }
            }
        }
        if (names.isEmpty()) problem(DriverPackageProblem.NotAZip, "no zip entries")
        metas[""]?.let { return DriverZipMeta("", it) }
        return when (metas.size) {
            0 -> problem(DriverPackageProblem.NoMeta, "no ${DriverPackage.META} in the zip")
            1 -> metas.entries.single().let { DriverZipMeta(it.key, it.value) }
            else -> problem(DriverPackageProblem.SeveralPackages, "${metas.size} packages in the zip")
        }
    }

    /** Copies the entry named [path] to [output], capped at [DriverZipLimits.libraryBytes]. */
    @Throws(IOException::class)
    fun copyLibrary(zip: ZipInputStream, path: String, output: OutputStream, limits: DriverZipLimits = DriverZipLimits()) {
        val budget = Budget(limits)
        zipErrors {
            while (true) {
                val entry = zip.nextEntry ?: break
                budget.entry()
                if (entry.isDirectory || entry.name != path) {
                    budget.drain(zip)
                } else {
                    budget.copy(zip, output, limits.libraryBytes, DriverPackageProblem.TooLarge)
                    return
                }
            }
        }
        problem(DriverPackageProblem.NoLibrary, "$path is not in the zip")
    }

    /** A relative path with no `..`, backslash, drive letter or NUL. */
    fun isSafe(name: String): Boolean =
        name.isNotEmpty() &&
            !name.startsWith(SEPARATOR) &&
            name.none { it in UNSAFE_CHARS } &&
            name.split(SEPARATOR).none { it == PARENT }

    /** `""` for `meta.json`, `folder/` for `folder/meta.json`; null for anything else. */
    private fun metaPrefix(name: String): String? {
        if (name == DriverPackage.META) return ""
        val folder = name.removeSuffix(SEPARATOR + DriverPackage.META)
        return if (folder != name && folder.isNotEmpty() && SEPARATOR !in folder) folder + SEPARATOR else null
    }

    private inline fun zipErrors(block: () -> Unit) {
        try {
            block()
        } catch (e: ZipException) {
            throw DriverPackageException(DriverPackageProblem.NotAZip, "unreadable zip: ${e.message}")
        } catch (e: IllegalArgumentException) {
            // ZipInputStream's answer to an entry name that isn't valid UTF-8.
            throw DriverPackageException(DriverPackageProblem.NotAZip, "unreadable zip: ${e.message}")
        }
    }

    private fun problem(problem: DriverPackageProblem, message: String): Nothing =
        throw DriverPackageException(problem, message)

    /** The entries and bytes one pass has read so far, against [limits]. */
    private class Budget(private val limits: DriverZipLimits) {
        private var entries = 0
        private var bytes = 0L
        private val buffer = ByteArray(BUFFER_BYTES)

        fun entry() {
            if (++entries > limits.entries) problem(DriverPackageProblem.TooLarge, "more than ${limits.entries} entries")
        }

        fun drain(input: InputStream) {
            while (true) {
                val read = input.read(buffer)
                if (read < 0) return
                count(read)
            }
        }

        fun copy(input: InputStream, output: OutputStream, max: Long, over: DriverPackageProblem) {
            var copied = 0L
            while (true) {
                val read = input.read(buffer)
                if (read < 0) return
                count(read)
                copied += read
                if (copied > max) problem(over, "entry over $max bytes")
                output.write(buffer, 0, read)
            }
        }

        private fun count(read: Int) {
            bytes += read
            if (bytes > limits.passBytes) problem(DriverPackageProblem.TooLarge, "more than ${limits.passBytes} bytes inflated")
        }
    }
}
