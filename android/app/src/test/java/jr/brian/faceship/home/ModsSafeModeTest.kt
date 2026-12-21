package jr.brian.faceship.home

import jr.brian.faceship.settings.FakeGameDataRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test

/** The mods list's side of safe mode: the last mod turned on, and turning a mod off. */
@OptIn(ExperimentalCoroutinesApi::class)
class ModsSafeModeTest {

    private val dispatcher = StandardTestDispatcher()
    private val store = FakeSafeModeStore()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.loaded(repository: FakeModRepository): ModsViewModel =
        ModsViewModel(repository, FakeGameDataRepository(), store).also {
            it.onIntent(ModsIntent.Refresh)
            advanceUntilIdle()
        }

    @Test
    fun `turning a mod on remembers it, turning one off doesn't`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a", "b"), enabled = listOf("a")))

        vm.onIntent(ModsIntent.Toggle("b"))
        advanceUntilIdle()
        assertEquals("b", store.lastMod)

        vm.onIntent(ModsIntent.Toggle("a"))
        advanceUntilIdle()
        assertEquals("b", store.lastMod)
    }

    @Test
    fun `turning on installed mods remembers the last of them`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"))
        repo.installResult = Result.success(listOf("x", "y"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.Import("content://picked"))
        advanceUntilIdle()
        vm.onIntent(ModsIntent.TurnOnInstalled)
        advanceUntilIdle()

        assertEquals("y", store.lastMod)
    }

    @Test
    fun `a failed save remembers nothing`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"))
        repo.saveError = "settings.toml is read-only"
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.Toggle("a"))
        advanceUntilIdle()

        assertNull(store.lastMod)
    }

    @Test
    fun `turn off turns an enabled mod off and leaves an off one alone`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"), enabled = listOf("a"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.TurnOff("a"))
        advanceUntilIdle()
        assertEquals(emptyList<String>(), repo.enabled)

        vm.onIntent(ModsIntent.TurnOff("b"))
        advanceUntilIdle()
        assertEquals(emptyList<String>(), repo.enabled)
        assertEquals(1, repo.saves.size)
    }
}
