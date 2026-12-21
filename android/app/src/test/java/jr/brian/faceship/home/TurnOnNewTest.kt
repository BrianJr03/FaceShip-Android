package jr.brian.faceship.home

import jr.brian.faceship.settings.FakeGameDataRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Turn on (and play) after a GameBanana install: the new folder isn't listed yet. */
@OptIn(ExperimentalCoroutinesApi::class)
class TurnOnNewTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `Turn on and play appends the new mod to the load order, then starts the game`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"), enabled = listOf("a"))
        val vm = ModsViewModel(repo, FakeGameDataRepository(), FakeSafeModeStore())
        vm.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()
        repo.folders += "new"
        val effect = async { vm.effects.first() }

        vm.onIntent(ModsIntent.TurnOnNew(listOf("new"), play = true))
        advanceUntilIdle()

        assertEquals(listOf("a", "new"), repo.enabled)
        assertEquals(ModsEffect.StartGame, effect.await())
        assertEquals(listOf("a" to true, "new" to true, "b" to false), vm.state.value.mods.map { it.name to it.enabled })
    }

    @Test
    fun `Turn on saves without playing`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a"))
        val vm = ModsViewModel(repo, FakeGameDataRepository(), FakeSafeModeStore())
        vm.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()
        repo.folders += "new"

        vm.onIntent(ModsIntent.TurnOnNew(listOf("new"), play = false))
        advanceUntilIdle()

        assertEquals(listOf("new"), repo.enabled)
        assertTrue(vm.state.value.mods.first { it.name == "new" }.enabled)
    }
}
