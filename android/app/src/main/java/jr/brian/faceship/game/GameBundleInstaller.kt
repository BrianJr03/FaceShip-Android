package jr.brian.faceship.game

import android.content.Context
import android.os.ParcelFileDescriptor
import android.os.storage.StorageManager
import android.util.Log
import androidx.core.net.toUri
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.io.FileInputStream
import java.io.FileNotFoundException
import java.io.IOException
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A game bundle copied into the drop folder, known by name, size and time so each copy is tried once. */
data class BundleDrop(val name: String, val sizeBytes: Long, val modifiedMillis: Long)

/** Brings a game bundle in from a picked document or the drop folder. */
interface GameBundleInstaller {
    /** The drop folder, as the setup checklist shows it. */
    val dropFolder: String

    /** Finishes or cleans up an import the app was closed during; call once at start. */
    suspend fun recover(onProgress: (BundleProgress) -> Unit): Result<BundleRecovery>

    /** The newest `faceship-game-*.zip` in the drop folder, if any. */
    suspend fun findDrop(): BundleDrop?

    /** [uri] is the content URI the system file picker returned. */
    suspend fun importDocument(uri: String, onProgress: (BundleProgress) -> Unit): Result<BundleImported>

    /** Imports [drop] and deletes it once it is in. */
    suspend fun importDrop(drop: BundleDrop, onProgress: (BundleProgress) -> Unit): Result<BundleImported>
}

/** One for the app: two home screens at once must not clear each other's staging folder. */
@Singleton
class DeviceGameBundleInstaller @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : GameBundleInstaller {

    private val home: File get() = context.getExternalFilesDir(null) ?: context.filesDir

    private val importer by lazy {
        GameBundleImporter(
            home = home,
            library = GameLibraryImporter(GameLibrary.file(context), GameLibrary.linkFailureMarker(context)),
            freeBytes = ::allocatableBytes,
        )
    }

    private val drops: File get() = File(home, DeviceGameLibraryInstaller.DROP_DIR)

    override val dropFolder: String get() = drops.absolutePath

    override suspend fun recover(onProgress: (BundleProgress) -> Unit): Result<BundleRecovery> =
        importer.recover(onProgress).logged("interrupted game bundle import not recovered")

    override suspend fun findDrop(): BundleDrop? = withContext(Dispatchers.IO) {
        drops.mkdirs()
        drops.listFiles().orEmpty()
            .filter { it.isFile && DROP_NAME.matches(it.name) }
            .maxByOrNull { it.lastModified() }
            ?.let { BundleDrop(it.name, it.length(), it.lastModified()) }
    }

    override suspend fun importDocument(uri: String, onProgress: (BundleProgress) -> Unit): Result<BundleImported> {
        val resolver = context.contentResolver
        val source = BundleSource {
            val descriptor = resolver.openFileDescriptor(uri.toUri(), READ) ?: throw FileNotFoundException(uri)
            ParcelFileDescriptor.AutoCloseInputStream(descriptor).channel
        }
        return importer.import(source, onProgress).logged("picked game bundle not imported")
    }

    override suspend fun importDrop(drop: BundleDrop, onProgress: (BundleProgress) -> Unit): Result<BundleImported> {
        val file = File(drops, drop.name)
        if (!DROP_NAME.matches(drop.name)) return Result.failure(BundleImportException(BundleProblem.CantRead))
        return importer.import({ FileInputStream(file).channel }, onProgress).onSuccess {
            withContext(Dispatchers.IO) { file.delete() }
        }.logged("dropped game bundle not imported")
    }

    /** Free space plus cached data the system would clear to make room; unknown lets the import try (a full disk then fails it). */
    private fun allocatableBytes(dir: File): Long {
        val storage = context.getSystemService(StorageManager::class.java)
        return try {
            storage.getAllocatableBytes(storage.getUuidForPath(dir))
        } catch (e: IOException) {
            Log.w(TAG, "allocatable space unknown", e)
            Long.MAX_VALUE
        }
    }

    private fun <T> Result<T>.logged(what: String): Result<T> = onFailure { Log.w(TAG, what, it) }

    companion object {
        /** What android/make-game-bundle.sh names its zip: faceship-game-<gameid>-c<contract>.zip. */
        val DROP_NAME = Regex("faceship-game-[A-Za-z0-9._-]+\\.zip")
        private const val READ = "r"
        private const val TAG = "GameBundle"
    }
}
