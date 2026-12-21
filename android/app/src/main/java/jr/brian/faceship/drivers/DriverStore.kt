package jr.brian.faceship.drivers

import android.content.Context
import androidx.compose.runtime.Immutable
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import java.util.UUID
import org.json.JSONException
import org.json.JSONObject

/** The settings key for the device's own Vulkan driver; every other key is a store id. */
const val SYSTEM_DRIVER = "system"

/** Where the store lives: [drivers] holds one folder per driver, [state] the store's own records. */
class DriverStoreDirs(val drivers: File, val state: File) {
    companion object {
        private const val DRIVERS = "drivers"
        private const val STATE = "driver-state"

        /** App-private and never backed up: the libraries are loaded from here, never from shared storage. */
        @JvmStatic
        fun of(context: Context): DriverStoreDirs =
            DriverStoreDirs(File(context.noBackupFilesDir, DRIVERS), File(context.noBackupFilesDir, STATE))
    }
}

/** A driver in the store, as the UI shows it. */
@Immutable
data class StoredDriver(
    val id: String,
    val name: String,
    val libraryName: String,
    val driverVersion: String?,
    val packageVersion: String?,
    val sha256: String,
    val importedAtMillis: Long,
)

/**
 * Several AdrenoTools packages in `drivers/<id>/` (meta.json as imported, the library, and the
 * store's own entry.json). Imports land in a staging folder and are renamed into place whole.
 * Every change holds [withLock], which both the main and the `:game` process honor.
 */
object DriverStore {
    private const val ENTRY = "entry.json"
    private const val KEY_SHA256 = "sha256"
    private const val KEY_IMPORTED_AT = "importedAt"
    private const val LOCK = "lock"
    private const val STAGING_PREFIX = ".import-"
    private const val TRASH_PREFIX = ".trash-"
    private const val FALLBACK_ID = "driver"
    private const val MAX_ID_LENGTH = 40
    private const val BUFFER_BYTES = 64 * 1024
    private val ID = Regex("[a-z0-9]+(-[a-z0-9]+)*")
    private val NOT_ID = Regex("[^a-z0-9]+")
    private val processLock = Any()

    fun isId(key: String): Boolean = key.length <= MAX_ID_LENGTH + ID_SUFFIX_ROOM && ID.matches(key) && key != SYSTEM_DRIVER

    /** A lowercase slug of [name] that is an id; never [SYSTEM_DRIVER]. */
    fun slug(name: String): String {
        val base = name.lowercase().replace(NOT_ID, "-").trim('-').take(MAX_ID_LENGTH).trim('-').ifEmpty { FALLBACK_ID }
        return if (base == SYSTEM_DRIVER) "$base-$FALLBACK_ID" else base
    }

    /** Runs [block] holding the store's lock across both processes. */
    fun <T> withLock(dirs: DriverStoreDirs, block: () -> T): T = synchronized(processLock) {
        if (!dirs.state.isDirectory && !dirs.state.mkdirs()) throw IOException("cannot make ${dirs.state}")
        RandomAccessFile(File(dirs.state, LOCK), "rw").use { file ->
            file.channel.lock().use { block() }
        }
    }

    /** Every usable driver, by name; broken or half-made folders are left out. */
    fun list(dirs: DriverStoreDirs): List<StoredDriver> =
        dirs.drivers.listFiles().orEmpty()
            .filter { it.isDirectory && isId(it.name) }
            .mapNotNull { entry(dirs, it.name) }
            .sortedWith(compareBy<StoredDriver> { it.name.lowercase() }.thenBy { it.id })

    fun entry(dirs: DriverStoreDirs, id: String): StoredDriver? {
        val files = find(dirs, id) ?: return null
        val record = readEntry(files.dir) ?: return null
        return files.toStored(id, record.first, record.second)
    }

    /** The checked package for [id]; null when it is not an id or not a usable driver. */
    fun find(dirs: DriverStoreDirs, id: String): DriverPackageFiles? {
        if (!isId(id)) return null
        return DriverPackage.readOrNull(File(dirs.drivers, id))
    }

    /**
     * Copies the package in [source] into the store. A library already there (same content and
     * name) is not copied twice: that driver is returned instead.
     */
    @Throws(IOException::class)
    fun import(dirs: DriverStoreDirs, source: File, nowMillis: Long): StoredDriver {
        val pkg = DriverPackage.read(source)
        return withLock(dirs) {
            if (!dirs.drivers.isDirectory && !dirs.drivers.mkdirs()) throw IOException("cannot make ${dirs.drivers}")
            clearLeftovers(dirs)
            val staging = File(dirs.drivers, STAGING_PREFIX + UUID.randomUUID())
            try {
                if (!staging.mkdirs()) throw IOException("cannot make $staging")
                Files.copy(pkg.metaFile.toPath(), File(staging, DriverPackage.META).toPath())
                val sha256 = copyHashing(pkg.library, File(staging, pkg.meta.libraryName))
                val existing = list(dirs).firstOrNull { it.sha256 == sha256 && it.libraryName == pkg.meta.libraryName }
                if (existing != null) return@withLock existing
                writeEntry(staging, sha256, nowMillis)
                val id = freeId(dirs, slug(pkg.meta.name))
                Files.move(staging.toPath(), File(dirs.drivers, id).toPath(), StandardCopyOption.ATOMIC_MOVE)
                entry(dirs, id) ?: throw IOException("imported driver $id can't be read back")
            } finally {
                if (staging.exists()) staging.deleteRecursively()
            }
        }
    }

    /** Takes [id] out of the store; true if it was there. */
    @Throws(IOException::class)
    fun remove(dirs: DriverStoreDirs, id: String): Boolean {
        require(isId(id)) { "not a driver id: $id" }
        return withLock(dirs) {
            val dir = File(dirs.drivers, id)
            if (!dir.exists()) return@withLock false
            val trash = File(dirs.drivers, TRASH_PREFIX + UUID.randomUUID())
            Files.move(dir.toPath(), trash.toPath(), StandardCopyOption.ATOMIC_MOVE)
            trash.deleteRecursively()
            true
        }
    }

    private fun freeId(dirs: DriverStoreDirs, base: String): String =
        generateSequence(1) { it + 1 }
            .map { if (it == 1) base else "$base-$it" }
            .first { !File(dirs.drivers, it).exists() }

    /** Staging and trash folders an earlier process left behind when it died mid-change. */
    private fun clearLeftovers(dirs: DriverStoreDirs) {
        dirs.drivers.listFiles().orEmpty()
            .filter { it.name.startsWith(STAGING_PREFIX) || it.name.startsWith(TRASH_PREFIX) }
            .forEach { it.deleteRecursively() }
    }

    private fun copyHashing(from: File, to: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        from.inputStream().use { input ->
            to.outputStream().use { output ->
                val buffer = ByteArray(BUFFER_BYTES)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    digest.update(buffer, 0, read)
                    output.write(buffer, 0, read)
                }
                output.fd.sync()
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private fun writeEntry(dir: File, sha256: String, nowMillis: Long) {
        File(dir, ENTRY).writeText(JSONObject().put(KEY_SHA256, sha256).put(KEY_IMPORTED_AT, nowMillis).toString())
    }

    private fun readEntry(dir: File): Pair<String, Long>? = try {
        val json = JSONObject(File(dir, ENTRY).readText())
        json.getString(KEY_SHA256) to json.getLong(KEY_IMPORTED_AT)
    } catch (e: IOException) {
        null
    } catch (e: JSONException) {
        null
    }

    private fun DriverPackageFiles.toStored(id: String, sha256: String, importedAt: Long) = StoredDriver(
        id = id,
        name = meta.name,
        libraryName = meta.libraryName,
        driverVersion = meta.driverVersion,
        packageVersion = meta.packageVersion,
        sha256 = sha256,
        importedAtMillis = importedAt,
    )

    /** Room for a `-N` suffix [freeId] adds to a full-length slug. */
    private const val ID_SUFFIX_ROOM = 8
}
