package jr.brian.faceship.home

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
        ModsViewModel(repository, FakeGameFiles(), FakeSafeModeStore()).also {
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
    fun `focusing Play or Import clears the selection`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a")))
        vm.onIntent(ModsIntent.SelectMod("a"))

        vm.onIntent(ModsIntent.SelectMod(null))

        assertNull(vm.state.value.selectedMod)
        assertNull(vm.state.value.selectedItem)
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

        vm.onIntent(ModsIntent.PickZip)
        advanceUntilIdle()

        assertEquals(ModsEffect.PickZip, effect.await())
    }
}
