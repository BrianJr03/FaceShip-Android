package jr.brian.faceship.cheats

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.net.toUri
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.io.IOException
import javax.inject.Inject
import javax.inject.Singleton
import jr.brian.faceship.R
import jr.brian.faceship.game.LibraryFeatures
import jr.brian.faceship.mods.FrontBridge
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** The player's imported cheat codes, per game ID, and the file the game reads for each. */
interface CheatRepository {
    /** The installed game's ID; null when no game is installed. */
    suspend fun installedGameId(): Result<String?>

    /** Whether the active game library runs the codes. */
    suspend fun library(): CheatsLibrary

    /**
     * [gameId]'s codes, writing the game's file again so it matches them. Codes kept from before
     * are checked against the installed game's program once per program file.
     */
    suspend fun codes(gameId: String): Result<List<CheatCode>>

    /** Reads the picked file ([uri], a content URI), parses it and merges its codes in by name. */
    suspend fun import(gameId: String, uri: String): Result<CheatImport>

    suspend fun setEnabled(gameId: String, name: String, enabled: Boolean): Result<List<CheatCode>>

    suspend fun remove(gameId: String, name: String): Result<List<CheatCode>>

    suspend fun removeAll(gameId: String): Result<Unit>
}

/** The active game library and cheats. */
enum class CheatsLibrary {
    /** It runs them. */
    Ready,

    /** Built before cheats existed: it ignores them. */
    Outdated,

    /** No usable library, or it couldn't be read: nothing to say. */
    Unknown,
}

/** A file the player picked: its bytes (at most [DeviceCheatRepository.MAX_FILE_BYTES]) and its name. */
class PickedFile(val bytes: ByteArray, val displayName: String?)

/**
 * Codes are kept in the app's own files (`cheats/<gameId>.json`); every change also writes the
 * game's `sb4-recomp/cheats/<gameId>.ini` under [home] with only the codes that are on and can run,
 * or deletes it when there are none. Files are parsed on the Rust side: text through
 * [FrontBridge.parseCheats], a GCT file through [FrontBridge.parseGct] as one code named after the file.
 */
@Singleton
class DeviceCheatRepository internal constructor(
    private val home: () -> File,
    private val store: () -> File,
    private val readUri: (String) -> PickedFile,
    private val parse: (text: String, mainDol: String) -> String?,
    private val parseGct: (bytes: ByteArray, name: String, mainDol: String) -> String?,
    private val gctFallbackName: () -> String,
    private val runsCheats: () -> Boolean?,
    private val io: CoroutineDispatcher,
) : CheatRepository {

    @Inject
    constructor(@ApplicationContext context: Context) : this(
        home = { context.getExternalFilesDir(null) ?: context.filesDir },
        store = { File(context.filesDir, STORE_DIR) },
        readUri = { uri -> readFile(context, uri) },
        parse = { text, mainDol -> FrontBridge.parseCheats(text, mainDol) },
        parseGct = { bytes, name, mainDol -> FrontBridge.parseGct(bytes, name, mainDol) },
        gctFallbackName = { context.getString(R.string.cheats_gct_default_name) },
        runsCheats = { LibraryFeatures.cheats(context) },
        io = Dispatchers.IO,
    )

    private val mutex = Mutex()

    /** The game ID and program file whose stored codes were last checked again, under [mutex]. */
    private var rechecked: String? = null

    override suspend fun installedGameId(): Result<String?> = work { CheatFiles.installedGameId(home()) }

    override suspend fun library(): CheatsLibrary = withContext(io) {
        when (runCatching(runsCheats).getOrNull()) {
            true -> CheatsLibrary.Ready
            false -> CheatsLibrary.Outdated
            null -> CheatsLibrary.Unknown
        }
    }

    override suspend fun codes(gameId: String): Result<List<CheatCode>> = work {
        val stored = read(gameId)
        val checked = recheck(gameId, stored)
        if (checked != null) save(gameId, checked) else writeIni(gameId, stored)
        checked ?: stored
    }

    override suspend fun import(gameId: String, uri: String): Result<CheatImport> = work {
        val parsed = parseFile(readUri(uri))
        val merged = CheatCodec.merge(read(gameId), parsed.codes)
        if (parsed.codes.isNotEmpty()) save(gameId, merged)
        CheatImport(codes = merged, added = parsed.codes.size, fileGameId = parsed.gameId)
    }

    override suspend fun setEnabled(gameId: String, name: String, enabled: Boolean): Result<List<CheatCode>> = work {
        val next = read(gameId).map { if (it.name == name && it.supported) it.copy(enabled = enabled) else it }
        save(gameId, next)
        next
    }

    override suspend fun remove(gameId: String, name: String): Result<List<CheatCode>> = work {
        val next = read(gameId).filterNot { it.name == name }
        save(gameId, next)
        next
    }

    override suspend fun removeAll(gameId: String): Result<Unit> = work { save(gameId, emptyList()) }

    private suspend fun <T> work(block: () -> T): Result<T> = withContext(io) {
        mutex.withLock { runCatching(block) }
    }

    private fun parseFile(file: PickedFile): ParsedCheats {
        if (!CheatFiles.isGct(file.bytes)) {
            return CheatCodec.parseAnswer(parse(file.bytes.toString(Charsets.UTF_8), mainDolPath()))
        }
        val name = CheatFiles.gctCodeName(file.displayName) ?: gctFallbackName()
        val parsed = CheatCodec.parseAnswer(parseGct(file.bytes, name, mainDolPath()))
        return parsed.copy(codes = parsed.codes.map { it.copy(gct = true) })
    }

    private fun mainDolPath(): String = CheatFiles.mainDol(home()).takeIf { it.isFile }?.absolutePath.orEmpty()

    /**
     * [stored] checked again against the game's program, when there is one and it wasn't already
     * for this game; null when nothing changed. A failed parse is tried again on the next read.
     */
    private fun recheck(gameId: String, stored: List<CheatCode>): List<CheatCode>? {
        val dol = CheatFiles.mainDol(home())
        if (!dol.isFile || stored.isEmpty()) return null
        val key = listOf(gameId, dol.absolutePath, dol.length(), dol.lastModified()).joinToString("\n")
        if (key == rechecked) return null
        return runCatching { CheatCodec.recheck(stored) { parse(it, dol.absolutePath) } }
            .onSuccess { rechecked = key }
            .getOrNull()
    }

    private fun storeFile(gameId: String): File {
        require(GAME_ID.matches(gameId)) { "not a game ID: $gameId" }
        return File(store(), gameId + STORE_SUFFIX)
    }

    private fun read(gameId: String): List<CheatCode> {
        val file = storeFile(gameId)
        return if (file.isFile) CheatCodec.decodeStore(file.readText()) else emptyList()
    }

    private fun save(gameId: String, codes: List<CheatCode>) {
        val file = storeFile(gameId)
        if (codes.isEmpty()) {
            file.delete()
        } else {
            writeAtomically(file, CheatCodec.encodeStore(codes))
        }
        writeIni(gameId, codes)
    }

    private fun writeIni(gameId: String, codes: List<CheatCode>) {
        val ini = CheatFiles.iniFile(home(), gameId)
        val text = CheatCodec.iniText(codes)
        if (text == null) ini.delete() else writeAtomically(ini, text)
    }

    private fun writeAtomically(file: File, text: String) {
        val dir = file.parentFile ?: throw IOException("no folder for ${file.name}")
        if (!dir.isDirectory && !dir.mkdirs()) throw IOException("could not make ${dir.name}")
        val tmp = File(dir, file.name + TMP_SUFFIX)
        tmp.writeText(text)
        if (!tmp.renameTo(file)) {
            tmp.delete()
            throw IOException("could not save ${file.name}")
        }
    }

    internal companion object {
        const val STORE_DIR = "cheats"
        private const val STORE_SUFFIX = ".json"
        private const val TMP_SUFFIX = ".tmp"

        /** Code files are a few KB; anything far past this isn't one. */
        const val MAX_FILE_BYTES = 1L shl 20
        private val GAME_ID = Regex("[A-Z0-9]{6}")

        private fun readFile(context: Context, uri: String): PickedFile {
            val parsed = uri.toUri()
            val input = context.contentResolver.openInputStream(parsed)
                ?: throw IOException("the picked file could not be opened")
            val bytes = input.use { it.readNBytes((MAX_FILE_BYTES + 1).toInt()) }
            if (bytes.size > MAX_FILE_BYTES) throw CheatParseException("the file is too big to be a code list")
            return PickedFile(bytes, displayName(context, parsed))
        }

        private fun displayName(context: Context, uri: Uri): String? = runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
        }.getOrNull()
    }
}
