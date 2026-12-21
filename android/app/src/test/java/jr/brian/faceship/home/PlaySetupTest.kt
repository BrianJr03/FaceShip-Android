package jr.brian.faceship.home

import androidx.lifecycle.SavedStateHandle
import java.io.File
import jr.brian.faceship.browse.ReadyAnswer
import jr.brian.faceship.browse.modsIntent
import jr.brian.faceship.browse.readyAnswers
import jr.brian.faceship.game.GameLibraryRepository
import jr.brian.faceship.game.GameLibraryStatus
import jr.brian.faceship.game.UnusableReason
import jr.brian.faceship.settings.FakeGameDataRepository
import jr.brian.faceship.settings.GameFolder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Play starts the game only with the game files and a usable game library; otherwise it opens setup. */
@OptIn(ExperimentalCoroutinesApi::class)
class PlaySetupTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private class FakeGameLibrary(var status: GameLibraryStatus) : GameLibraryRepository {
        override suspend fun status(): GameLibraryStatus = status
    }

    private val ready = GameLibraryStatus.Ready(File("libmain.so"), bundled = false)

    private fun TestScope.loaded(
        library: GameLibraryStatus,
        gameData: FakeGameDataRepository = FakeGameDataRepository(),
        saved: SavedStateHandle = SavedStateHandle(),
        fake: FakeGameLibrary = FakeGameLibrary(library),
    ): ModsViewModel = ModsViewModel(
        FakeModRepository(listOf("a")),
        gameData,
        FakeSafeModeStore(),
        saved,
        gameLibrary = fake,
    ).also {
        it.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()
    }

    @Test
    fun `with the library ready, Play starts the game`() = runTest(dispatcher) {
        val vm = loaded(ready)
        val effect = async { vm.effects.first() }

        vm.onIntent(ModsIntent.Play)
        advanceUntilIdle()

        assertTrue(vm.state.value.canPlay)
        assertFalse(vm.state.value.setupNeeded)
        assertEquals(ModsEffect.StartGame, effect.await())
    }

    @Test
    fun `with the library missing, Play opens setup and never starts the game`() = runTest(dispatcher) {
        val vm = loaded(GameLibraryStatus.Missing)
        val effect = async { vm.effects.first() }

        vm.onIntent(ModsIntent.Play)
        advanceUntilIdle()

        assertFalse(vm.state.value.canPlay)
        assertTrue(vm.state.value.setupNeeded)
        assertEquals(LibrarySetup.Missing, vm.state.value.setup.library)
        assertEquals(1, vm.state.value.setupAsked)
        assertEquals(ModsEffect.OpenSetup, effect.await())
    }

    @Test
    fun `an unusable library needs setup too and keeps its reason`() = runTest(dispatcher) {
        val vm = loaded(GameLibraryStatus.Unusable(UnusableReason.WrongArchitecture))

        assertTrue(vm.state.value.setupNeeded)
        assertEquals(LibrarySetup.Unusable(UnusableReason.WrongArchitecture), vm.state.value.setup.library)
    }

    @Test
    fun `missing game files also make Play open setup`() = runTest(dispatcher) {
        val gameData = FakeGameDataRepository()
        gameData.status = gameData.status.copy(gameFiles = GameFolder(present = false, path = "extracted"))
        val vm = loaded(ready, gameData = gameData)
        val effect = async { vm.effects.first() }

        vm.onIntent(ModsIntent.Play)
        advanceUntilIdle()

        assertEquals(ModsEffect.OpenSetup, effect.await())
    }

    @Test
    fun `each Play that asks for setup counts, so the checklist takes focus again`() = runTest(dispatcher) {
        val vm = loaded(GameLibraryStatus.Missing)

        vm.onIntent(ModsIntent.Play)
        vm.onIntent(ModsIntent.OpenSetup)
        advanceUntilIdle()

        assertEquals(2, vm.state.value.setupAsked)
    }

    @Test
    fun `a library added later is picked up on the next refresh`() = runTest(dispatcher) {
        val fake = FakeGameLibrary(GameLibraryStatus.Missing)
        val vm = loaded(GameLibraryStatus.Missing, fake = fake)
        assertTrue(vm.state.value.setupNeeded)

        fake.status = ready
        vm.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()

        assertTrue(vm.state.value.canPlay)
        assertEquals(LibrarySetup.Ready(bundled = false), vm.state.value.setup.library)
    }

    @Test
    fun `nothing is asked of setup while the first load runs`() {
        val loading = ModsUiState(setup = GameSetup(library = LibrarySetup.Missing))

        assertFalse(loading.setupNeeded)
        assertFalse(loading.canPlay)
    }

    @Test
    fun `the dev extra hides a library that is there`() {
        assertEquals(LibrarySetup.Missing, librarySetup(ready, fakeMissing = true))
        assertEquals(LibrarySetup.Ready(bundled = false), librarySetup(ready, fakeMissing = false))
    }

    @Test
    fun `the ready offer sets up the game in place of Play`() {
        assertEquals(listOf(ReadyAnswer.SetUpGame, ReadyAnswer.NotNow), readyAnswers(on = true, setupNeeded = true))
        assertEquals(
            listOf(ReadyAnswer.TurnOn, ReadyAnswer.SetUpGame, ReadyAnswer.NotNow),
            readyAnswers(on = false, setupNeeded = true),
        )
        assertEquals(ModsIntent.OpenSetup, ReadyAnswer.SetUpGame.modsIntent(listOf("a")))
    }
}
