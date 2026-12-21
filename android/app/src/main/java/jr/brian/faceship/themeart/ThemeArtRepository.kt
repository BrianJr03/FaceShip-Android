package jr.brian.faceship.themeart

import android.content.Context
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton
import jr.brian.faceship.settings.FolderContents
import jr.brian.faceship.settings.GameDataRepository
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * The Galaxy theme's pictures (and the Loadout game card's logo in every theme), taken from the
 * player's own `extracted/` game files and kept only on the device (the no-backup folder;
 * `extracted/` is only ever read). Saved art is read at start, in any process. Work runs app wide,
 * so leaving a screen doesn't stop a build.
 */
interface ThemeArtRepository {
    val state: StateFlow<ThemeArtState>

    /**
     * Checks the saved art against the game files: when they changed since it was built, it is
     * rebuilt while [state] stays [ThemeArtState.Ready] with the old art. With no art yet and game
     * files in place, it is built the same quiet way (never shown as [ThemeArtState.Building] or
     * [ThemeArtState.Failed]), unless the player cleared it; a quiet build that found nothing isn't
     * tried again for the same game files.
     */
    fun refresh()

    /** Builds the art, reporting [ThemeArtState.Building]. Ignored while a build runs. */
    fun build()

    /** Stops a build; the saved art (or none) stays. */
    fun cancel()

    /** Deletes the saved art; [refresh] then leaves it gone until the next [build]. */
    fun clear()

    /** How much room the saved art takes, in bytes; 0 with none. */
    suspend fun savedBytes(): Long

    /** No art and nothing built, for screens and tests that don't use it. */
    object None : ThemeArtRepository {
        override val state: StateFlow<ThemeArtState> = MutableStateFlow(ThemeArtState.None)
        override fun refresh() = Unit
        override fun build() = Unit
        override fun cancel() = Unit
        override fun clear() = Unit
        override suspend fun savedBytes(): Long = 0L
    }
}

@Singleton
class DeviceThemeArtRepository internal constructor(
    private val store: ThemeArtStore,
    private val gameData: GameDataRepository,
    private val extracted: () -> File,
    private val extractor: ThemeArtExtractor,
    private val scope: CoroutineScope,
    private val io: CoroutineDispatcher,
) : ThemeArtRepository {

    @Inject constructor(
        @ApplicationContext context: Context,
        gameData: GameDataRepository,
    ) : this(
        store = ThemeArtStore(File(context.noBackupFilesDir, THEME_ART_DIR)),
        gameData = gameData,
        extracted = { File(context.getExternalFilesDir(null) ?: context.filesDir, EXTRACTED_DIR) },
        extractor = NativeThemeArtExtractor,
        scope = CoroutineScope(SupervisorJob() + Dispatchers.Default),
        io = Dispatchers.IO,
    )

    private val _state = MutableStateFlow<ThemeArtState>(ThemeArtState.None)
    override val state: StateFlow<ThemeArtState> = _state.asStateFlow()

    private val mutex = Mutex()
    private val loaded: Job = scope.launch { showSaved() }

    /** The build, silent rebuild or clear running, if any. */
    private var job: Job? = null

    /** The game files a quiet first build found nothing in, so it isn't run on every resume. */
    @Volatile private var quietMiss: String? = null

    override fun refresh() {
        if (job?.isActive == true) return
        job = scope.launch {
            loaded.join()
            val saved = files { store.load() }
            if (saved == null && files { store.cleared() }) return@launch
            val key = currentKey() ?: return@launch
            when {
                saved != null -> if (saved.key != key) make(silent = true)
                key != quietMiss -> if (!make(silent = true)) quietMiss = key
            }
        }
    }

    override fun build() {
        if (job?.isActive == true && _state.value is ThemeArtState.Building) return
        val previous = job
        job = scope.launch {
            previous?.cancelAndJoin()
            loaded.join()
            make(silent = false)
        }
    }

    override fun cancel() {
        job?.cancel()
    }

    override fun clear() {
        val previous = job
        job = scope.launch {
            previous?.cancelAndJoin()
            loaded.join()
            files { store.clear() }
            _state.value = ThemeArtState.None
        }
    }

    override suspend fun savedBytes(): Long = files { store.bytes() }

    private suspend fun showSaved(): ThemeArtStore.Saved? {
        val saved = files { store.load() }
        _state.value = saved?.let { ready(it.art) } ?: ThemeArtState.None
        return saved
    }

    private suspend fun currentKey(): String? =
        gameData.gameFiles().getOrNull()?.takeIf { it.folder.present }?.contents?.let(::artKey)

    /**
     * Builds the art; [silent] keeps [state] on the art shown until the new art is ready. True when
     * art was saved.
     */
    private suspend fun make(silent: Boolean): Boolean {
        fun fail(reason: ThemeArtFailure): Boolean {
            if (!silent) _state.value = ThemeArtState.Failed(reason)
            return false
        }
        if (!silent) _state.value = ThemeArtState.Building(0f)
        val key = currentKey() ?: return fail(ThemeArtFailure.NO_GAME_FILES)
        val dir = runCatching { files { store.newBuild() } }.getOrElse { return fail(ThemeArtFailure.NOT_SAVED) }
        try {
            val written = mutableMapOf<ThemeArtPiece, File>()
            val pieces = ThemeArtPiece.entries
            pieces.forEachIndexed { index, piece ->
                val pixels = withContext(io) { extract(piece) }
                if (pixels != null) {
                    val file = File(dir, piece.key + PNG)
                    withContext(io) { PngWriter.write(file, pixels) }
                    written[piece] = file
                }
                if (!silent) _state.value = ThemeArtState.Building((index + 1).toFloat() / pieces.size)
            }
            if (written.isEmpty()) {
                files { store.discard(dir) }
                return fail(ThemeArtFailure.NOTHING_FOUND)
            }
            val saved = files { store.commit(dir, key, written) }
            _state.value = ready(saved.art)
            return true
        } catch (e: CancellationException) {
            withContext(NonCancellable) {
                files { store.discard(dir) }
                showSaved()
            }
            throw e
        } catch (e: Exception) {
            withContext(NonCancellable) { files { store.discard(dir) } }
            return fail(ThemeArtFailure.NOT_SAVED)
        }
    }

    // A library that fails to load is a missing piece, not a crash.
    private fun extract(piece: ThemeArtPiece): ArtPixels? = try {
        extractor.extract(extracted(), piece)
    } catch (e: Exception) {
        null
    } catch (e: LinkageError) {
        null
    }

    private suspend fun <T> files(work: () -> T): T = withContext(io) { mutex.withLock { work() } }

    internal companion object {
        const val THEME_ART_DIR = "theme-art"
        const val EXTRACTED_DIR = "extracted"
        const val PNG = ".png"

        /** Bump when android/front `theme_art.rs` picks or sizes pictures differently. */
        const val EXTRACTOR_VERSION = 2

        /** What saved art was built from: the extractor and the game files' contents. */
        fun artKey(contents: FolderContents): String =
            "$EXTRACTOR_VERSION:${contents.files}:${contents.bytes}:${contents.newestMillis}"

        fun ready(art: ThemeArt) = ThemeArtState.Ready(art, partial = art.missing.isNotEmpty())
    }
}
