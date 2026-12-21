package jr.brian.faceship.loadouts

import jr.brian.faceship.settings.FakeSharedPreferences
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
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
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class LoadoutsViewModelTest {

    private val dispatcher = StandardTestDispatcher()
    private val prefs = FakeSharedPreferences()
    private var ids = 0
    private val repository = PrefsLoadoutRepository(lazyOf(prefs), dispatcher) { "id${++ids}" }

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.loaded(): LoadoutsViewModel = LoadoutsViewModel(repository).also { advanceUntilIdle() }

    private fun TestScope.send(vm: LoadoutsViewModel, intent: LoadoutsIntent) {
        vm.onIntent(intent)
        advanceUntilIdle()
    }

    @Test
    fun `save adds the current list and closes the editor`() = runTest(dispatcher) {
        val vm = loaded()
        assertFalse(vm.state.value.loading)
        send(vm, LoadoutsIntent.StartNew)
        assertEquals(LoadoutEditor.New, vm.state.value.editor)

        send(vm, LoadoutsIntent.Create("Speedrun", listOf("a", "b")))

        val state = vm.state.value
        assertEquals(listOf(Loadout("id1", "Speedrun", listOf("a", "b"))), state.loadouts)
        assertEquals("id1", state.activeId)
        assertNull(state.editor)
    }

    @Test
    fun `a taken name keeps the editor open with a notice`() = runTest(dispatcher) {
        val vm = loaded()
        send(vm, LoadoutsIntent.Create("Speedrun", emptyList()))
        send(vm, LoadoutsIntent.StartNew)

        send(vm, LoadoutsIntent.Create("SPEEDRUN", listOf("a")))

        assertEquals(LoadoutEditor.New, vm.state.value.editor)
        assertEquals(LoadoutNotice.NameTaken("SPEEDRUN"), vm.state.value.notice)
        send(vm, LoadoutsIntent.DismissNotice)
        assertNull(vm.state.value.notice)
    }

    @Test
    fun `switch hands the set to the mods list and makes it active`() = runTest(dispatcher) {
        val vm = loaded()
        send(vm, LoadoutsIntent.Create("One", listOf("a", "b")))
        send(vm, LoadoutsIntent.Create("Two", listOf("c")))
        send(vm, LoadoutsIntent.ToggleList)

        send(vm, LoadoutsIntent.Switch("id1"))

        assertEquals(LoadoutsEffect.Apply(listOf("a", "b")), vm.effects.first())
        assertEquals("id1", vm.state.value.activeId)
        assertFalse(vm.state.value.expanded)
        assertEquals("id1", repository.saved.first().activeId)
    }

    @Test
    fun `rename and delete go through their editors`() = runTest(dispatcher) {
        val vm = loaded()
        send(vm, LoadoutsIntent.Create("One", listOf("a")))
        send(vm, LoadoutsIntent.StartRename("id1"))
        assertEquals(LoadoutEditor.Rename("id1", "One"), vm.state.value.editor)

        send(vm, LoadoutsIntent.Rename("id1", "Uno"))
        assertEquals("Uno", vm.state.value.loadouts.single().name)
        assertNull(vm.state.value.editor)

        send(vm, LoadoutsIntent.StartDelete("id1"))
        assertEquals(LoadoutEditor.ConfirmDelete("id1", "Uno"), vm.state.value.editor)
        send(vm, LoadoutsIntent.Delete("id1"))
        assertTrue(vm.state.value.loadouts.isEmpty())
        assertNull(vm.state.value.editor)
    }

    @Test
    fun `a failed save shows a notice`() = runTest(dispatcher) {
        val vm = loaded()
        prefs.failCommits = true

        send(vm, LoadoutsIntent.Create("One", emptyList()))

        assertEquals(LoadoutNotice.SaveFailed, vm.state.value.notice)
    }

    @Test
    fun `the list matches a saved set or has unsaved changes`() {
        val state = LoadoutsUiState(
            loadouts = listOf(
                Loadout("1", "One", listOf("a", "b")),
                Loadout("2", "Two", listOf("b", "a")),
                Loadout("3", "Three", listOf("b", "a")),
            ),
            activeId = "3",
        )
        val installed = listOf("a", "b", "c")

        assertEquals("1", state.current(listOf("a", "b"), installed)?.id)
        // Two match: the active one wins.
        assertEquals("3", state.current(listOf("b", "a"), installed)?.id)
        assertNull(state.current(listOf("a"), installed))
        assertNull(state.current(listOf("a", "b", "c"), installed))
    }

    @Test
    fun `a set with missing mods matches what switching turned on`() {
        val state = LoadoutsUiState(loadouts = listOf(Loadout("1", "One", listOf("gone", "a"))))

        assertEquals("1", state.current(listOf("a"), installed = listOf("a", "b"))?.id)
        assertNull(state.current(listOf("a"), installed = listOf("a", "gone")))
    }
}
