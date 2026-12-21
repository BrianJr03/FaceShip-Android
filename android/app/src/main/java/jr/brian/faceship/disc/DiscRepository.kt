package jr.brian.faceship.disc

import android.content.Context
import android.os.storage.StorageManager
import android.util.Log
import androidx.core.net.toUri
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The player's disc image (and, for one that needs it, their key file) picked through the system file picker. */
interface DiscRepository {
    /** [imageUri] is the picked image's content URI; [key] the key file's bytes, or null. */
    suspend fun inspect(imageUri: String, key: ByteArray?): Result<DiscInfo>

    /** The picked key file's bytes; a file too big to be a key is a [DiscProblem.BadKeyFile]. */
    suspend fun readKey(keyUri: String): Result<ByteArray>

    /** Extracts the game into the game files folder (`extracted/`). */
    suspend fun extract(imageUri: String, key: ByteArray?, onProgress: (ExtractProgress) -> Unit): Result<Unit>

    /** Deletes what an extraction the system cut off left behind. */
    suspend fun clearLeftovers()
}

/** One for the app: two home screens at once must not clear each other's staging folder. */
@Singleton
class DeviceDiscRepository @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : DiscRepository {

    private val extraction = DiscExtraction(
        home = { context.getExternalFilesDir(null) ?: context.filesDir },
        extractor = NativeDiscExtractor,
        freeBytes = ::allocatableBytes,
    )

    /**
     * Counts space the system would free from caches too, as StorageManager advises. Unknown
     * storage skips the check: running out mid-way is still caught and said.
     */
    private fun allocatableBytes(folder: File): Long = runCatching {
        val storage = context.getSystemService(StorageManager::class.java)
        storage.getAllocatableBytes(storage.getUuidForPath(folder))
    }.getOrDefault(Long.MAX_VALUE)

    /** Read where it is: the descriptor goes to Rust, so a 4 GB image is never copied. */
    private fun opener(uri: String) = ImageOpener {
        val file = context.contentResolver.openFileDescriptor(uri.toUri(), READ) ?: throw FileNotFoundException(uri)
        file.detachFd()
    }

    override suspend fun inspect(imageUri: String, key: ByteArray?): Result<DiscInfo> =
        extraction.inspect(opener(imageUri), key).logged("disc image not read")

    override suspend fun readKey(keyUri: String): Result<ByteArray> = withContext(Dispatchers.IO) {
        runCatching {
            val stream = context.contentResolver.openInputStream(keyUri.toUri()) ?: throw FileNotFoundException(keyUri)
            val bytes = try {
                stream.use { it.readNBytes(MAX_KEY_FILE_BYTES + 1) }
            } catch (e: IOException) {
                throw DiscExtractException(DiscProblem.CantRead, e.message, e)
            }
            if (bytes.size > MAX_KEY_FILE_BYTES) throw DiscExtractException(DiscProblem.BadKeyFile)
            bytes
        }.recoverCatching { e ->
            throw if (e is DiscExtractException) e else DiscExtractException(DiscProblem.CantRead, e.message, e)
        }
    }

    override suspend fun extract(imageUri: String, key: ByteArray?, onProgress: (ExtractProgress) -> Unit): Result<Unit> =
        extraction.extract(opener(imageUri), key, onProgress).logged("disc image not extracted")

    override suspend fun clearLeftovers() {
        extraction.clearLeftovers()
    }

    private fun <T> Result<T>.logged(what: String): Result<T> = onFailure { Log.w(TAG, what, it) }

    private companion object {
        const val TAG = "DiscExtract"
        const val READ = "r"
        /** A key file is 16 bytes, or 32 hex digits with perhaps some spacing. */
        const val MAX_KEY_FILE_BYTES = 256
    }
}
