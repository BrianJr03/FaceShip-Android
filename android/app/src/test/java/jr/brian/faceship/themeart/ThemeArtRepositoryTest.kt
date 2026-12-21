package jr.brian.faceship.themeart

import java.io.File
import javax.imageio.ImageIO
import jr.brian.faceship.settings.FakeGameDataRepository
import jr.brian.faceship.settings.FolderContents
import jr.brian.faceship.settings.GameFilesSnapshot
import jr.brian.faceship.settings.GameFolder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ThemeArtRepositoryTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val home by lazy { File(temp.root, "theme-art") }
    private val extracted by lazy { File(temp.root, "extracted").also { File(it, "files").mkdirs() } }
    private val gameData = FakeGameDataRepository()
    private var contents = FolderContents(files = 10, bytes = 1_000, newestMillis = 5)
    private var present = true
    private val asked = mutableListOf<ThemeArtPiece>()

    /** Synthetic pictures: a flat color per piece, nothing from the game. */
    private var extractor = ThemeArtExtractor { _, piece ->
        asked += piece
        flat(piece.ordinal + 1, 2, piece.ordinal.toByte())
    }

    init {
        gameData.gameFiles = {
            Result.success(GameFilesSnapshot(GameFolder(present, "extracted"), contents.takeIf { present }))
        }
    }

    // Not backgroundScope: advanceUntilIdle doesn't wait for its work.
    private fun TestScope.repository(
        scope: CoroutineScope = CoroutineScope(SupervisorJob() + StandardTestDispatcher(testScheduler)),
    ) = DeviceThemeArtRepository(
        store = ThemeArtStore(home),
        gameData = gameData,
        extracted = { extracted },
        extractor = { dir, piece -> extractor.extract(dir, piece) },
        scope = scope,
        io = StandardTestDispatcher(testScheduler),
    )

    @Test
    fun `nothing saved is None`() = runTest {
        val repo = repository()
        advanceUntilIdle()
        assertEquals(ThemeArtState.None, repo.state.value)
    }

    @Test
    fun `a build saves every piece as a PNG and reports progress`() = runTest {
        val repo = repository()
        advanceUntilIdle()
        val seen = mutableListOf<ThemeArtState>()
        val watch = watch(repo, seen)
        repo.build()
        advanceUntilIdle()
        watch.cancel()

        val ready = repo.state.value as ThemeArtState.Ready
        assertFalse(ready.partial)
        ThemeArtPiece.entries.forEach { piece ->
            val path = requireNotNull(ready.art.path(piece))
            val image = ImageIO.read(File(path))
            assertEquals(piece.ordinal + 1, image.width)
            assertEquals(2, image.height)
            assertTrue(path.startsWith(home.absolutePath))
        }
        assertNull(ready.art.starBit)
        val progress = seen.filterIsInstance<ThemeArtState.Building>().map { it.progress }
        assertEquals(0f, progress.first())
        assertEquals(1f, progress.last())
        assertTrue(File(extracted, "files").isDirectory)
    }

    @Test
    fun `missing pieces make partial art`() = runTest {
        extractor = ThemeArtExtractor { _, piece -> if (piece == ThemeArtPiece.SHIP) null else flat(4, 4, 1) }
        val repo = repository()
        repo.build()
        advanceUntilIdle()

        val ready = repo.state.value as ThemeArtState.Ready
        assertTrue(ready.partial)
        assertEquals(listOf(ThemeArtPiece.SHIP), ready.art.missing)
    }

    @Test
    fun `no game files or no pictures fail`() = runTest {
        present = false
        val repo = repository()
        repo.build()
        advanceUntilIdle()
        assertEquals(ThemeArtState.Failed(ThemeArtFailure.NO_GAME_FILES), repo.state.value)

        present = true
        extractor = ThemeArtExtractor { _, _ -> null }
        repo.build()
        advanceUntilIdle()
        assertEquals(ThemeArtState.Failed(ThemeArtFailure.NOTHING_FOUND), repo.state.value)
        assertTrue(buildFolders().isEmpty())
    }

    @Test
    fun `an extractor that throws is a missing piece`() = runTest {
        extractor = ThemeArtExtractor { _, piece ->
            if (piece == ThemeArtPiece.LOGO) throw UnsatisfiedLinkError("no library") else flat(1, 1, 1)
        }
        val repo = repository()
        repo.build()
        advanceUntilIdle()
        assertEquals(listOf(ThemeArtPiece.LOGO), (repo.state.value as ThemeArtState.Ready).art.missing)
    }

    @Test
    fun `saved art is read at start, as in the game's process`() = runTest {
        repository().build()
        advanceUntilIdle()
        asked.clear()

        val other = repository()
        advanceUntilIdle()
        assertTrue(other.state.value is ThemeArtState.Ready)
        assertTrue(asked.isEmpty())
    }

    @Test
    fun `refresh with the same game files does nothing`() = runTest {
        val repo = repository()
        repo.build()
        advanceUntilIdle()
        val art = (repo.state.value as ThemeArtState.Ready).art
        asked.clear()

        repo.refresh()
        advanceUntilIdle()
        assertTrue(asked.isEmpty())
        assertEquals(art, (repo.state.value as ThemeArtState.Ready).art)
    }

    @Test
    fun `refresh after the game files change rebuilds without showing a build`() = runTest {
        val repo = repository()
        repo.build()
        advanceUntilIdle()
        val old = (repo.state.value as ThemeArtState.Ready).art
        contents = contents.copy(newestMillis = 99)

        val seen = mutableListOf<ThemeArtState>()
        val watch = watch(repo, seen)
        repo.refresh()
        advanceUntilIdle()
        watch.cancel()

        assertTrue(seen.none { it is ThemeArtState.Building || it is ThemeArtState.None })
        val new = (repo.state.value as ThemeArtState.Ready).art
        assertNotEquals(old.logo, new.logo)
        assertFalse(File(old.logo!!).exists())
        assertTrue(File(new.logo!!).isFile)
        assertEquals(1, buildFolders().size)
    }

    @Test
    fun `refresh without saved art builds it quietly once game files are there`() = runTest {
        present = false
        val repo = repository()
        repo.refresh()
        advanceUntilIdle()
        assertTrue(asked.isEmpty())
        assertEquals(ThemeArtState.None, repo.state.value)

        present = true
        val seen = mutableListOf<ThemeArtState>()
        val watch = watch(repo, seen)
        repo.refresh()
        advanceUntilIdle()
        watch.cancel()

        assertTrue(seen.none { it is ThemeArtState.Building || it is ThemeArtState.Failed })
        assertTrue(requireNotNull((repo.state.value as ThemeArtState.Ready).art.logo).let { File(it).isFile })
    }

    @Test
    fun `a quiet build that finds nothing isn't tried again for the same game files`() = runTest {
        extractor = ThemeArtExtractor { _, piece ->
            asked += piece
            null
        }
        val repo = repository()
        repo.refresh()
        advanceUntilIdle()
        assertEquals(ThemeArtState.None, repo.state.value)
        assertEquals(ThemeArtPiece.entries.size, asked.size)

        asked.clear()
        repo.refresh()
        advanceUntilIdle()
        assertTrue(asked.isEmpty())

        contents = contents.copy(files = 11)
        repo.refresh()
        advanceUntilIdle()
        assertEquals("new game files are tried", ThemeArtPiece.entries.size, asked.size)
    }

    @Test
    fun `refresh after clear builds nothing until the player builds again`() = runTest {
        val repo = repository()
        repo.build()
        advanceUntilIdle()
        repo.clear()
        advanceUntilIdle()
        asked.clear()

        repo.refresh()
        advanceUntilIdle()
        assertTrue(asked.isEmpty())
        assertEquals(ThemeArtState.None, repo.state.value)

        repo.build()
        advanceUntilIdle()
        assertTrue(repo.state.value is ThemeArtState.Ready)
        assertFalse(ThemeArtStore(home).cleared())
    }

    @Test
    fun `cancel keeps the saved art and leaves no half build`() = runTest {
        val repo = repository()
        repo.build()
        advanceUntilIdle()
        val saved = repo.state.value

        contents = contents.copy(files = 11)
        extractor = ThemeArtExtractor { _, piece ->
            if (piece == ThemeArtPiece.BACKDROP) repo.cancel()
            flat(1, 1, 1)
        }
        repo.build()
        advanceUntilIdle()

        assertEquals(saved, repo.state.value)
        assertEquals(1, buildFolders().size)
    }

    @Test
    fun `clear deletes the art and never the game files`() = runTest {
        val repo = repository()
        repo.build()
        advanceUntilIdle()

        repo.clear()
        advanceUntilIdle()
        assertEquals(ThemeArtState.None, repo.state.value)
        assertTrue(home.walkTopDown().none { it.isFile && it.name.endsWith(".png") })
        assertTrue(File(extracted, "files").isDirectory)
    }

    @Test
    fun `the key changes with the extractor's input`() {
        val a = DeviceThemeArtRepository.artKey(FolderContents(1, 2, 3))
        assertEquals(a, DeviceThemeArtRepository.artKey(FolderContents(1, 2, 3)))
        assertNotEquals(a, DeviceThemeArtRepository.artKey(FolderContents(1, 2, 4)))
        assertTrue(a.startsWith("${DeviceThemeArtRepository.EXTRACTOR_VERSION}:"))
    }

    private fun TestScope.watch(repo: ThemeArtRepository, seen: MutableList<ThemeArtState>): Job =
        backgroundScope.launch(UnconfinedTestDispatcher(testScheduler)) { repo.state.collect { seen += it } }

    private fun buildFolders(): List<File> =
        File(home, "v1").listFiles().orEmpty().filter { it.isDirectory }

    private fun flat(width: Int, height: Int, value: Byte) =
        ArtPixels(width, height, ByteArray(width * height * 4) { if (it % 4 == 3) -1 else value })
}
