package jr.brian.faceship.game

import android.content.Context
import android.provider.OpenableColumns
import android.util.Log
import androidx.core.net.toUri
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.io.FileInputStream
import java.io.FileNotFoundException
import java.io.InputStream
import javax.inject.Inject
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A library copied into the adb drop folder, known by size and time so each copy is tried once. */
data class DropFile(val sizeBytes: Long, val modifiedMillis: Long)

/** Brings the player's game library in from a picked document or the drop folder, or removes it. */
interface GameLibraryInstaller {
    /** The drop folder's file, as the setup checklist shows it. */
    val dropPath: String

    suspend fun hasPlayerCopy(): Boolean

    /** The file waiting in the drop folder, if any. */
    suspend fun findDrop(): DropFile?

    /** [uri] is the content URI the system file picker returned. */
    suspend fun importDocument(uri: String, onProgress: (ImportProgress) -> Unit): Result<Unit>

    /** Imports the drop folder's file and deletes it once it is in. */
    suspend fun importDrop(onProgress: (ImportProgress) -> Unit): Result<Unit>

    suspend fun remove(): Result<Unit>
}

class DeviceGameLibraryInstaller @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : GameLibraryInstaller {

    private val importer = GameLibraryImporter(GameLibrary.file(context), GameLibrary.linkFailureMarker(context))

    private val drop: File
        get() = File(File(context.getExternalFilesDir(null) ?: context.filesDir, DROP_DIR), GameLibrary.FILE_NAME)

    override val dropPath: String get() = drop.absolutePath

    override suspend fun hasPlayerCopy(): Boolean = importer.hasPlayerCopy()

    override suspend fun findDrop(): DropFile? = withContext(Dispatchers.IO) {
        val file = drop
        // So the folder is there to copy into.
        file.parentFile?.mkdirs()
        if (file.isFile) DropFile(file.length(), file.lastModified()) else null
    }

    override suspend fun importDocument(uri: String, onProgress: (ImportProgress) -> Unit): Result<Unit> {
        val parsed = uri.toUri()
        val resolver = context.contentResolver
        val size = withContext(Dispatchers.IO) {
            runCatching {
                resolver.query(parsed, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { cursor ->
                    if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getLong(0) else null
                }
            }.getOrNull()
        }
        val source = object : LibrarySource {
            override val sizeBytes: Long? = size

            override fun open(): InputStream =
                resolver.openInputStream(parsed) ?: throw FileNotFoundException(uri)
        }
        return importer.import(source, onProgress).map { }.logged("picked game library not imported")
    }

    override suspend fun importDrop(onProgress: (ImportProgress) -> Unit): Result<Unit> {
        val file = drop
        val source = object : LibrarySource {
            override val sizeBytes: Long = file.length()

            override fun open(): InputStream = FileInputStream(file)
        }
        return importer.import(source, onProgress).map {
            withContext(Dispatchers.IO) { file.delete() }
            Unit
        }.logged("dropped game library not imported")
    }

    override suspend fun remove(): Result<Unit> = importer.remove().logged("game library not removed")

    private fun <T> Result<T>.logged(what: String): Result<T> = onFailure { Log.w(TAG, what, it) }

    companion object {
        /** Under Android/data/jr.brian.faceship/files, beside extracted/. */
        const val DROP_DIR = "import"
        private const val TAG = "GameLibrary"
    }
}
