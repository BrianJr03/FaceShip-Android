package jr.brian.faceship.home

import androidx.lifecycle.SavedStateHandle
import jr.brian.faceship.mods.ModBridgeException
import jr.brian.faceship.settings.FakeGameDataRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ModsViewModelTest {

    private val dispatcher = StandardTestDispatcher()
    private val safeMode = FakeSafeModeStore()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.loaded(
        repository: FakeModRepository,
        gameData: FakeGameDataRepository = FakeGameDataRepository(),
        saved: SavedStateHandle = SavedStateHandle(),
    ): ModsViewModel = ModsViewModel(repository, gameData, safeMode, saved).also {
        it.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()
    }

    private fun ModsViewModel.names() = state.value.mods.map { it.name to it.enabled }

    @Test
    fun `lists enabled mods in load order, then the rest by name`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("c", "B", "a", "d"), enabled = listOf("d", "a")))

        assertFalse(vm.state.value.loading)
        assertEquals(listOf("d" to true, "a" to true, "B" to false, "c" to false), vm.names())
        val first = vm.state.value.mods[0]
        assertEquals(1, first.position)
        assertFalse(first.canMoveUp)
        assertTrue(first.canMoveDown)
        assertNull(vm.state.value.mods[2].position)
    }

    @Test
    fun `drops enabled names whose folder is gone`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a"), enabled = listOf("gone", "a")))

        assertEquals(listOf("a" to true), vm.names())
    }

    @Test
    fun `turning a mod on appends it and saves`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b", "c"), enabled = listOf("b"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.Toggle("a"))
        assertEquals(listOf("b" to true, "a" to true, "c" to false), vm.names())
        advanceUntilIdle()

        assertEquals(listOf("b", "a"), repo.enabled)
    }

    @Test
    fun `turning a mod off removes it and saves`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"), enabled = listOf("a", "b"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.Toggle("a"))
        advanceUntilIdle()

        assertEquals(listOf("b"), repo.enabled)
        assertEquals(listOf("b" to true, "a" to false), vm.names())
    }

    @Test
    fun `move up and down reorder the enabled list`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b", "c"), enabled = listOf("a", "b", "c"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.MoveUp("c"))
        advanceUntilIdle()
        assertEquals(listOf("a", "c", "b"), repo.enabled)

        vm.onIntent(ModsIntent.MoveDown("a"))
        advanceUntilIdle()
        assertEquals(listOf("c", "a", "b"), repo.enabled)
    }

    @Test
    fun `moves past either end are ignored`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"), enabled = listOf("a", "b"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.MoveUp("a"))
        vm.onIntent(ModsIntent.MoveDown("b"))
        advanceUntilIdle()

        assertTrue(repo.saves.isEmpty())
    }

    @Test
    fun `a failed save reloads from disk and says why`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"), enabled = emptyList())
        val vm = loaded(repo)
        repo.saveError = "settings.toml is read-only"

        vm.onIntent(ModsIntent.Toggle("a"))
        advanceUntilIdle()

        assertEquals(listOf("a" to false), vm.names())
        assertEquals(HomeMessage.SaveFailed("settings.toml is read-only"), vm.state.value.message)
    }

    @Test
    fun `import lists the new mod turned off and offers to turn it on`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"), enabled = listOf("a"))
        repo.installResult = Result.success(listOf("new"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.Import("content://picked"))
        assertTrue(vm.state.value.importing)
        advanceUntilIdle()

        assertFalse(vm.state.value.importing)
        assertEquals(HomeMessage.Installed(listOf("new")), vm.state.value.message)
        assertEquals(listOf("a" to true, "new" to false), vm.names())

        vm.onIntent(ModsIntent.TurnOnInstalled)
        advanceUntilIdle()
        assertNull(vm.state.value.message)
        assertEquals(listOf("a", "new"), repo.enabled)
    }

    @Test
    fun `an import that made mods selects the first and sends the deck to Loadout`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"), enabled = listOf("a"))
        repo.installResult = Result.success(listOf("new"))
        val vm = loaded(repo)
        val effect = async { vm.effects.first() }

        vm.onIntent(ModsIntent.Import("content://picked"))
        advanceUntilIdle()

        assertEquals("new", vm.state.value.selectedMod)
        assertEquals(ModsEffect.Imported, effect.await())
    }

    @Test
    fun `a failed import stays where it is`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"), enabled = listOf("a"))
        repo.installResult = Result.failure(IllegalStateException("not a zip"))
        val vm = loaded(repo)
        val effects = mutableListOf<ModsEffect>()
        backgroundScope.launch { vm.effects.collect { effects += it } }

        vm.onIntent(ModsIntent.Import("content://picked"))
        advanceUntilIdle()

        assertNull(vm.state.value.selectedMod)
        assertTrue(effects.isEmpty())
    }

    @Test
    fun `a failed import shows the reason`() = runTest(dispatcher) {
        val repo = FakeModRepository()
        repo.installResult = Result.failure(ModBridgeException("not a zip"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.Import("content://picked"))
        advanceUntilIdle()

        assertEquals(HomeMessage.ImportFailed("not a zip"), vm.state.value.message)
        assertFalse(vm.state.value.importing)
    }

    @Test
    fun `an import that made no mods says so`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository())

        vm.onIntent(ModsIntent.Import("content://picked"))
        advanceUntilIdle()

        assertEquals(HomeMessage.ImportEmpty, vm.state.value.message)
    }

    @Test
    fun `missing game files block Play until a check finds them`() = runTest(dispatcher) {
        val gameData = FakeGameDataRepository(status = withGameFiles(present = false))
        val vm = loaded(FakeModRepository(), gameData)

        assertFalse(vm.state.value.gameFilesPresent)
        assertFalse(vm.state.value.canPlay)
        assertEquals("Android/data/x/files/extracted", vm.state.value.setup.gameFiles.path)

        gameData.status = withGameFiles(present = true)
        vm.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()
        assertTrue(vm.state.value.canPlay)
    }

    @Test
    fun `Play does nothing while the game files are missing`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(), FakeGameDataRepository(status = withGameFiles(present = false)))

        val effects = mutableListOf<ModsEffect>()
        backgroundScope.launch { vm.effects.collect { effects += it } }
        vm.onIntent(ModsIntent.Play)
        advanceUntilIdle()

        assertTrue(effects.isEmpty())
    }

    @Test
    fun `the dev extra hides game files that are there`() = runTest(dispatcher) {
        val saved = SavedStateHandle(mapOf(ModsViewModel.EXTRA_FAKE_NO_GAME_FILES to true))
        val vm = loaded(FakeModRepository(), saved = saved)

        assertFalse(vm.state.value.gameFilesPresent)
        assertFalse(vm.state.value.canPlay)
    }

    @Test
    fun `an unreadable game folder counts as missing`() = runTest(dispatcher) {
        val gameData = FakeGameDataRepository()
        val vm = loaded(FakeModRepository(), gameData)
        assertTrue(vm.state.value.canPlay)

        gameData.failStatus = true
        vm.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()

        assertFalse(vm.state.value.canPlay)
        assertEquals("Android/data/x/files/extracted", vm.state.value.setup.gameFiles.path)
    }

    private fun withGameFiles(present: Boolean) = FakeGameDataRepository.status().let {
        it.copy(gameFiles = it.gameFiles.copy(present = present))
    }

    @Test
    fun `Play starts the game after pending saves`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"))
        val vm = loaded(repo)
        val effect = async { vm.effects.first() }

        vm.onIntent(ModsIntent.Toggle("a"))
        vm.onIntent(ModsIntent.Play)
        advanceUntilIdle()

        assertEquals(ModsEffect.StartGame, effect.await())
        assertEquals(listOf("a"), repo.enabled)
    }

    @Test
    fun `a failed load shows the reason and clears once a reload works`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"))
        repo.listError = "mods folder unreadable"
        val vm = loaded(repo)

        assertEquals(HomeMessage.LoadFailed("mods folder unreadable"), vm.state.value.message)

        repo.listError = null
        vm.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()
        assertNull(vm.state.value.message)
        assertEquals(listOf("a" to false), vm.names())
    }
}
