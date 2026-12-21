package jr.brian.faceship.home

import jr.brian.faceship.settings.FakeGameDataRepository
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
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ModSelectionTest {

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
    fun `focusing a mod selects it with its riivolution files`() = runTest(dispatcher) {
        val vm = loaded(
            FakeModRepository(listOf("a", "b"), enabled = listOf("b"), xmls = mapOf("a" to listOf("a.xml"))),
        )

        vm.onIntent(ModsIntent.SelectMod("a"))

        val selected = vm.state.value.selectedItem
        assertEquals("a", selected?.name)
        assertEquals(listOf("a.xml"), selected?.xmls)
    }

    @Test
    fun `the showcase falls back to the first mod until one is selected`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a", "b"), enabled = listOf("b")))

        assertNull(vm.state.value.selectedMod)
        assertEquals("b", vm.state.value.showcased?.name)
    }

    @Test
    fun `a deck tap and a filmstrip focus select the same mod for both screens`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a", "b", "c"), enabled = listOf("a")))

        vm.onIntent(ModsIntent.SelectMod("c"))
        assertEquals("c", vm.state.value.showcased?.name)

        vm.onIntent(ModsIntent.SelectMod("b"))
        assertEquals("b", vm.state.value.showcased?.name)
    }

    @Test
    fun `selection follows a mod toggled under focus`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a", "b"), enabled = listOf("b")))
        vm.onIntent(ModsIntent.SelectMod("a"))

        vm.onIntent(ModsIntent.Toggle("a"))

        assertEquals(2, vm.state.value.selectedItem?.position)
    }

    @Test
    fun `a selected mod that is gone shows no details`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"))
        val vm = loaded(repo)
        vm.onIntent(ModsIntent.SelectMod("a"))

        repo.folders.remove("a")
        vm.onIntent(ModsIntent.Refresh)
        advanceUntilIdle()

        assertNull(vm.state.value.selectedItem)
    }

    @Test
    fun `import from the bottom screen asks for the file picker`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository())
        val effect = async { vm.effects.first() }

        vm.onIntent(ModsIntent.PickArchive)
        advanceUntilIdle()

        assertEquals(ModsEffect.PickArchive, effect.await())
    }
}
