package jr.brian.faceship.home

import androidx.lifecycle.SavedStateHandle
import jr.brian.faceship.settings.FakeGameDataRepository
import jr.brian.faceship.settings.FolderContents
import jr.brian.faceship.settings.GameFilesSnapshot
import jr.brian.faceship.settings.GameFolder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The checklist noticing game files copied over while the home screen is open. */
@OptIn(ExperimentalCoroutinesApi::class)
class GameFilesArrivalTest {

    private val dispatcher = StandardTestDispatcher()
    private val gameData = FakeGameDataRepository(status = withGameFiles(present = false))

    // What the copy has put in extracted/ so far: null until the marker lands.
    private var copied: FolderContents? = null

    @Before
    fun setUp() {
        Dispatchers.setMain(dispatcher)
        gameData.gameFiles = { folder ->
            Result.success(GameFilesSnapshot(GameFolder(present = copied != null, path = folder ?: "extracted"), copied))
        }
    }

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.watching(saved: SavedStateHandle = SavedStateHandle()): ModsViewModel =
        ModsViewModel(FakeModRepository(), gameData, FakeSafeModeStore(), saved).also {
            it.onIntent(ModsIntent.Refresh)
            it.onIntent(ModsIntent.WatchGameFiles(on = true))
            runCurrent()
        }

    /** The copy finishing also makes the full status read see the files. */
    private fun land(files: Int) {
        copied = FolderContents(files = files, bytes = files * 100L, newestMillis = files.toLong())
        gameData.status = withGameFiles(present = true)
    }

    @Test
    fun `files copied while open show once the copy settles`() = runTest(dispatcher) {
        val vm = watching()
        assertFalse(vm.state.value.gameFilesPresent)

        land(files = 1)
        advanceTimeBy(GAME_FILES_POLL_MILLIS * 2)
        land(files = 50)
        advanceTimeBy(GAME_FILES_SETTLE_MILLIS - 1)
        runCurrent()
        assertFalse(vm.state.value.gameFilesPresent)

        advanceTimeBy(GAME_FILES_POLL_MILLIS + 1)
        runCurrent()
        assertTrue(vm.state.value.gameFilesPresent)
        assertTrue(vm.state.value.canPlay)

        val asked = gameData.gameFilesAsked.size
        advanceTimeBy(GAME_FILES_SETTLE_MILLIS * 4)
        assertEquals("stops watching once found", asked, gameData.gameFilesAsked.size)
    }

    @Test
    fun `a stopped screen does not watch`() = runTest(dispatcher) {
        val vm = watching()
        vm.onIntent(ModsIntent.WatchGameFiles(on = false))
        runCurrent()
        val asked = gameData.gameFilesAsked.size

        land(files = 1)
        advanceTimeBy(GAME_FILES_SETTLE_MILLIS * 4)

        assertEquals(asked, gameData.gameFilesAsked.size)
        assertFalse(vm.state.value.gameFilesPresent)
    }

    @Test
    fun `the fake missing dev extra stays missing`() = runTest(dispatcher) {
        land(files = 1)
        val vm = watching(SavedStateHandle(mapOf(ModsViewModel.EXTRA_FAKE_NO_GAME_FILES to true)))
        val reads = gameData.statusCalls

        advanceTimeBy(GAME_FILES_SETTLE_MILLIS * 4)

        assertFalse(vm.state.value.gameFilesPresent)
        assertEquals("never reloads", reads, gameData.statusCalls)
        vm.onIntent(ModsIntent.WatchGameFiles(on = false))
    }

    @Test
    fun `the scratch dev extra watches that folder instead`() = runTest(dispatcher) {
        gameData.status = withGameFiles(present = true)
        val vm = watching(SavedStateHandle(mapOf(ModsViewModel.EXTRA_GAME_FILES_DIR to "scratch")))
        assertFalse(vm.state.value.gameFilesPresent)
        assertEquals("scratch", vm.state.value.setup.gameFiles.path)

        land(files = 3)
        advanceTimeBy(GAME_FILES_SETTLE_MILLIS + GAME_FILES_POLL_MILLIS * 2)
        runCurrent()

        assertTrue(vm.state.value.gameFilesPresent)
        assertTrue(gameData.gameFilesAsked.all { it == "scratch" })
    }

    private fun withGameFiles(present: Boolean) = FakeGameDataRepository.status().let {
        it.copy(gameFiles = it.gameFiles.copy(present = present))
    }
}
