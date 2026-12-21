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
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ApplyLoadoutTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.loaded(repository: FakeModRepository): ModsViewModel =
        ModsViewModel(repository, FakeGameDataRepository(), FakeSafeModeStore()).also {
            it.onIntent(ModsIntent.Refresh)
            advanceUntilIdle()
        }

    @Test
    fun `switching writes the set in its order and turns the rest off`() = runTest(dispatcher) {
        val repository = FakeModRepository(listOf("a", "b", "c"), enabled = listOf("a"))
        val vm = loaded(repository)

        vm.onIntent(ModsIntent.ApplyLoadout(listOf("c", "b")))
        advanceUntilIdle()

        assertEquals(listOf("c", "b"), repository.enabled)
        assertEquals(listOf("c", "b"), vm.state.value.mods.filter { it.enabled }.map { it.name })
        assertNull(vm.state.value.message)
    }

    @Test
    fun `mods missing from disk are skipped with a notice`() = runTest(dispatcher) {
        val repository = FakeModRepository(listOf("a", "b"), enabled = emptyList())
        val vm = loaded(repository)
        // Deleted after the list was read: the switch reads the folder again.
        repository.folders.remove("b")

        vm.onIntent(ModsIntent.ApplyLoadout(listOf("gone", "b", "a")))
        advanceUntilIdle()

        assertEquals(listOf("a"), repository.enabled)
        assertEquals(HomeMessage.LoadoutMissing(listOf("gone", "b")), vm.state.value.message)
    }

    @Test
    fun `the same set again saves nothing`() = runTest(dispatcher) {
        val repository = FakeModRepository(listOf("a", "b"), enabled = listOf("b", "a"))
        val vm = loaded(repository)

        vm.onIntent(ModsIntent.ApplyLoadout(listOf("b", "a")))
        advanceUntilIdle()

        assertTrue(repository.saves.isEmpty())
    }
}
