package jr.brian.faceship.disc

import java.io.File
import java.io.IOException
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONException
import org.json.JSONObject

/** Why a disc image wasn't extracted; each has its own sentence in the setup checklist. */
sealed interface DiscProblem {
    /** Not a Wii disc image, or a damaged one. */
    data object NotADisc : DiscProblem

    /** A Wii disc, but not Super Mario Galaxy 2. */
    data object OtherGame : DiscProblem

    /** Super Mario Galaxy 2 in a version the game can't run. */
    data object OtherVersion : DiscProblem

    /** The image keeps the game encrypted and needs the key file. */
    data object KeyNeeded : DiscProblem

    /** The key file isn't a key (16 bytes, or 32 hex digits). */
    data object BadKeyFile : DiscProblem

    /** The key file doesn't decrypt this disc. */
    data object WrongKey : DiscProblem

    /** Not enough free space for the extracted files. */
    data class NoSpace(val neededBytes: Long?, val freeBytes: Long?) : DiscProblem

    /** The picked image (or key file) couldn't be opened or read. */
    data object CantRead : DiscProblem

    /** Reading the image or writing the files failed part of the way. */
    data object Failed : DiscProblem
}

class DiscExtractException(val problem: DiscProblem, message: String? = null, cause: Throwable? = null) :
    Exception(message ?: problem.toString(), cause)

/** What the picked image is. [bytes] (what the extracted files take) is null until it can be read. */
data class DiscInfo(val gameId: String, val needsKey: Boolean, val bytes: Long?)

/** [doneFiles] of [totalFiles] written (total 0 until the disc's file list is read). */
data class ExtractProgress(val doneFiles: Int, val totalFiles: Int)

/** Opens the picked image once more and hands over a detached descriptor (the extractor closes it). */
fun interface ImageOpener {
    @Throws(IOException::class)
    fun open(): Int
}

/**
 * Extracts the player's disc image into [home]'s `extracted/` through [extractor]: the files go
 * into a staging folder ([STAGING], which the game files check never looks at) and are renamed
 * to `extracted/` only once the extractor returns whole, so `sys/main.dol` never shows up in a
 * half-written folder. A failed or canceled extraction deletes the staging folder.
 */
class DiscExtraction(
    private val home: () -> File,
    private val extractor: DiscExtractor,
    /** What can be written in a folder (StorageManager's allocatable bytes on the device). */
    private val freeBytes: (File) -> Long,
    private val io: CoroutineDispatcher = Dispatchers.IO,
    private val pollMillis: Long = PROGRESS_INTERVAL_MS,
) {
    private val nextJob = AtomicLong()

    /** The staging folder is one extraction's at a time, and never cleared under one. */
    private val mutex = Mutex()

    /** What the image is; with [key] also checks the key and counts the bytes. */
    suspend fun inspect(image: ImageOpener, key: ByteArray?): Result<DiscInfo> = withContext(io) {
        runCatching { parseInfo(extractor.inspect(open(image), key)) }
    }

    /**
     * Checks the image, the key and the free space, then extracts. Cancellation stops the
     * extractor, waits for it, clears the staging folder and is rethrown.
     */
    suspend fun extract(image: ImageOpener, key: ByteArray?, onProgress: (ExtractProgress) -> Unit): Result<Unit> =
        withContext(io) {
            mutex.withLock {
                val root = home()
                val staging = File(root, STAGING)
                try {
                    val info = parseInfo(extractor.inspect(open(image), key))
                    val needed = info.bytes ?: throw DiscExtractException(DiscProblem.KeyNeeded)
                    val free = freeBytes(root)
                    if (free < needed + SPACE_MARGIN_BYTES) {
                        throw DiscExtractException(DiscProblem.NoSpace(needed + SPACE_MARGIN_BYTES, free))
                    }
                    staging.deleteRecursively()
                    if (!staging.mkdirs()) throw DiscExtractException(DiscProblem.Failed, "staging folder not made")
                    onProgress(ExtractProgress(0, 0))
                    run(image, key, staging, onProgress)
                    promote(staging, File(root, GAME_FILES))
                    Result.success(Unit)
                } catch (e: DiscExtractException) {
                    Result.failure(e)
                } catch (e: IOException) {
                    Result.failure(DiscExtractException(DiscProblem.Failed, e.message, e))
                } finally {
                    staging.deleteRecursively()
                }
            }
        }

    /** A staging folder left by an extraction the system cut off (the app closed mid-way). */
    suspend fun clearLeftovers() = withContext(io) {
        mutex.withLock { File(home(), STAGING).deleteRecursively() }
    }

    private suspend fun run(image: ImageOpener, key: ByteArray?, staging: File, onProgress: (ExtractProgress) -> Unit) =
        coroutineScope {
            val jobId = nextJob.incrementAndGet()
            val poller = launch {
                while (isActive) {
                    delay(pollMillis)
                    parseProgress(extractor.progress(jobId))?.takeIf { it.totalFiles > 0 }?.let(onProgress)
                }
            }
            // Opened inside, so a cancel before it starts leaves no descriptor behind.
            val call = async(io) { extractor.extract(jobId, open(image), key, staging.absolutePath) }
            val answer = try {
                call.await()
            } catch (e: CancellationException) {
                extractor.cancel(jobId)
                throw e
            } finally {
                poller.cancel()
            }
            val summary = parseAnswer(answer)
            val files = summary.optInt(KEY_FILES)
            onProgress(ExtractProgress(files, files))
        }

    /** The whole staging folder becomes `extracted/`; a folder there without the marker was never whole. */
    private fun promote(staging: File, target: File) {
        if (!File(staging, GAME_MARKER).isFile) throw DiscExtractException(DiscProblem.Failed, "no $GAME_MARKER")
        // Copied over USB while this ran: theirs is kept.
        if (File(target, GAME_MARKER).isFile) return
        if (target.exists() && !target.deleteRecursively()) throw IOException("old ${target.name} not cleared")
        if (!staging.renameTo(target)) throw IOException("${staging.name} not renamed to ${target.name}")
    }

    private fun open(image: ImageOpener): Int = try {
        image.open()
    } catch (e: IOException) {
        throw DiscExtractException(DiscProblem.CantRead, e.message, e)
    } catch (e: SecurityException) {
        throw DiscExtractException(DiscProblem.CantRead, e.message, e)
    }

    companion object {
        const val GAME_FILES = "extracted"
        /** Starts with a dot: never a folder name the game files check or the dev extras take. */
        const val STAGING = ".extracting"
        const val GAME_MARKER = "sys/main.dol"
        /** Room left over beyond the files themselves (folders, the file system's own blocks). */
        const val SPACE_MARGIN_BYTES = 64L * 1024 * 1024
        private const val PROGRESS_INTERVAL_MS = 250L
        private const val KEY_FILES = "files"
    }
}

private const val KEY_ERROR = "error"
private const val KEY_PROBLEM = "problem"

/** The Rust side's answer, or its failure as a [DiscExtractException]. */
internal fun parseAnswer(raw: String?): JSONObject {
    val json = try {
        JSONObject(raw ?: throw DiscExtractException(DiscProblem.Failed, "no answer"))
    } catch (e: JSONException) {
        throw DiscExtractException(DiscProblem.Failed, "unreadable answer", e)
    }
    if (json.has(KEY_ERROR)) {
        val problem = when (json.optString(KEY_PROBLEM)) {
            "not_a_disc" -> DiscProblem.NotADisc
            "other_game" -> DiscProblem.OtherGame
            "other_version" -> DiscProblem.OtherVersion
            "key_needed" -> DiscProblem.KeyNeeded
            "bad_key_file" -> DiscProblem.BadKeyFile
            "wrong_key" -> DiscProblem.WrongKey
            "no_space" -> DiscProblem.NoSpace(null, null)
            "stopped" -> throw CancellationException("extraction stopped")
            else -> DiscProblem.Failed
        }
        throw DiscExtractException(problem, json.optString(KEY_ERROR))
    }
    return json
}

internal fun parseInfo(raw: String?): DiscInfo {
    val json = parseAnswer(raw)
    return DiscInfo(
        gameId = json.optString("gameId"),
        needsKey = json.optBoolean("needsKey"),
        bytes = if (json.isNull("bytes")) null else json.optLong("bytes"),
    )
}

internal fun parseProgress(raw: String?): ExtractProgress? = runCatching {
    val json = JSONObject(raw ?: return null)
    ExtractProgress(json.optInt("done"), json.optInt("total"))
}.getOrNull()
