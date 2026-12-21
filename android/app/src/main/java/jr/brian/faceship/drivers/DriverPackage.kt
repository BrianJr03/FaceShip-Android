package jr.brian.faceship.drivers

import java.io.File
import java.io.FileInputStream
import java.io.IOException
import jr.brian.faceship.driver.DriverLibraryFiles
import jr.brian.faceship.game.GameLibrary
import org.json.JSONException
import org.json.JSONObject

/** An AdrenoTools package's meta.json, as far as the app reads it. */
data class DriverMeta(
    val name: String,
    val libraryName: String,
    val driverVersion: String?,
    val packageVersion: String?,
)

/** Why a folder can't be used as a driver package. */
enum class DriverPackageProblem {
    NoMeta,
    UnreadableMeta,

    /** libraryName is not a plain `.so` file name inside the package folder. */
    BadLibraryName,
    NoLibrary,

    /** The library is not a 64-bit arm64 ELF file. */
    NotArm64Library,

    /** A picked file that isn't a zip, or is too damaged to read. */
    NotAZip,

    /** A zip entry with an absolute path, `..`, or a name used twice. */
    UnsafePath,

    /** Too many entries, too much to inflate, or a library over the size cap. */
    TooLarge,

    /** A zip with meta.json in more than one top-level folder and none at its root. */
    SeveralPackages,
}

class DriverPackageException(val problem: DriverPackageProblem, message: String) : IOException(message)

/** A checked package: [library] is [meta]'s libraryName, a file inside [dir]. */
class DriverPackageFiles(val dir: File, val meta: DriverMeta, val metaFile: File, val library: File)

/**
 * Reads and checks an AdrenoTools package folder (meta.json and its library). The only place
 * meta.json's libraryName is trusted, so the check can be shared with other readers of it.
 */
object DriverPackage {
    const val META = "meta.json"
    private const val KEY_LIBRARY = "libraryName"
    private const val KEY_NAME = "name"
    private const val KEY_DRIVER_VERSION = "driverVersion"
    private const val KEY_PACKAGE_VERSION = "packageVersion"
    private const val ELF_HEADER_BYTES = 20

    fun isPlainLibraryName(name: String): Boolean = DriverLibraryFiles.isPlainLibraryName(name)

    /** [name] in [dir], only when its canonical path stays directly inside [dir]. */
    fun libraryIn(dir: File, name: String): File? = try {
        DriverLibraryFiles.inside(dir, name)
    } catch (e: IOException) {
        null
    }

    @Throws(DriverPackageException::class)
    fun read(dir: File): DriverPackageFiles {
        val metaFile = File(dir, META)
        if (!metaFile.isFile) throw DriverPackageException(DriverPackageProblem.NoMeta, "no $META in $dir")
        val meta = readMeta(metaFile)
        val library = libraryIn(dir, meta.libraryName)
            ?: throw DriverPackageException(DriverPackageProblem.BadLibraryName, "not a plain library name: ${meta.libraryName}")
        if (!library.isFile) throw DriverPackageException(DriverPackageProblem.NoLibrary, "missing ${meta.libraryName}")
        if (!isArm64Elf(library)) throw DriverPackageException(DriverPackageProblem.NotArm64Library, "not an arm64 library: ${meta.libraryName}")
        return DriverPackageFiles(dir, meta, metaFile, library)
    }

    fun readOrNull(dir: File): DriverPackageFiles? = try {
        read(dir)
    } catch (e: DriverPackageException) {
        null
    }

    /** Parses a meta.json file; [DriverPackageProblem.UnreadableMeta] when it is too large or not valid. */
    @Throws(DriverPackageException::class)
    fun readMeta(file: File): DriverMeta = try {
        if (file.length() > DriverLibraryFiles.META_MAX_BYTES) {
            throw DriverPackageException(DriverPackageProblem.UnreadableMeta, "$META is too large")
        }
        val json = JSONObject(file.readText())
        val library = json.getString(KEY_LIBRARY)
        DriverMeta(
            name = json.optString(KEY_NAME).trim().ifBlank { library },
            libraryName = library,
            driverVersion = json.optString(KEY_DRIVER_VERSION).trim().ifBlank { null },
            packageVersion = json.optString(KEY_PACKAGE_VERSION).trim().ifBlank { null },
        )
    } catch (e: JSONException) {
        throw DriverPackageException(DriverPackageProblem.UnreadableMeta, "unreadable $META: ${e.message}")
    } catch (e: IOException) {
        throw DriverPackageException(DriverPackageProblem.UnreadableMeta, "unreadable $META: ${e.message}")
    }

    private fun isArm64Elf(file: File): Boolean = try {
        val header = FileInputStream(file).use { it.readNBytes(ELF_HEADER_BYTES) }
        GameLibrary.headerProblem(header) == null
    } catch (e: IOException) {
        false
    }
}
