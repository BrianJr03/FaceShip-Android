package jr.brian.faceship.home

import android.view.KeyEvent
import jr.brian.faceship.deck.LoadoutKeyResult
import jr.brian.faceship.deck.LoadoutKeys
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

/** The Loadout's gamepad buttons (X, Y, and A, B, left and right while carrying) and the deck's drag. */
@OptIn(ExperimentalCoroutinesApi::class)
class LoadoutControlsTest {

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

    /** Presses [keyCode] on the top screen's Loadout; true when the Loadout used it. */
    private fun TestScope.press(vm: ModsViewModel, keyCode: Int): Boolean {
        val result = LoadoutKeys.resolve(keyCode, down = true, repeatCount = 0, state = vm.state.value)
        if (result is LoadoutKeyResult.Send) vm.onIntent(result.intent)
        advanceUntilIdle()
        return result != LoadoutKeyResult.Pass
    }

    private fun ModsViewModel.onNames() = state.value.mods.filter { it.enabled }.map { it.name }

    @Test
    fun `X toggles the showcased mod on and off`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"), enabled = listOf("a"))
        val vm = loaded(repo)
        vm.onIntent(ModsIntent.SelectMod("b"))

        assertTrue(press(vm, KeyEvent.KEYCODE_BUTTON_X))
        assertEquals(listOf("a", "b"), repo.enabled)

        press(vm, KeyEvent.KEYCODE_BUTTON_X)
        assertEquals(listOf("a"), repo.enabled)
    }

    @Test
    fun `X with no mods does nothing and is not passed on`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository())

        assertTrue(press(vm, KeyEvent.KEYCODE_BUTTON_X))
    }

    @Test
    fun `Y picks up, right moves, A drops and saves once`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b", "c"), enabled = listOf("a", "b", "c"))
        val vm = loaded(repo)
        vm.onIntent(ModsIntent.SelectMod("a"))

        press(vm, KeyEvent.KEYCODE_BUTTON_Y)
        assertEquals("a", vm.state.value.carrying)
        press(vm, KeyEvent.KEYCODE_DPAD_RIGHT)
        press(vm, KeyEvent.KEYCODE_DPAD_RIGHT)
        assertEquals(listOf("b", "c", "a"), vm.onNames())
        assertEquals(3, vm.state.value.showcased?.position)
        assertTrue(repo.saves.isEmpty())

        press(vm, KeyEvent.KEYCODE_BUTTON_A)
        assertNull(vm.state.value.carrying)
        assertEquals(listOf(listOf("b", "c", "a")), repo.saves)
    }

    @Test
    fun `Y drops too, and moving past either end stays put`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"), enabled = listOf("a", "b"))
        val vm = loaded(repo)
        vm.onIntent(ModsIntent.SelectMod("b"))

        press(vm, KeyEvent.KEYCODE_BUTTON_Y)
        press(vm, KeyEvent.KEYCODE_DPAD_RIGHT)
        press(vm, KeyEvent.KEYCODE_DPAD_LEFT)
        press(vm, KeyEvent.KEYCODE_DPAD_LEFT)
        press(vm, KeyEvent.KEYCODE_BUTTON_Y)

        assertNull(vm.state.value.carrying)
        assertEquals(listOf("b", "a"), repo.enabled)
    }

    @Test
    fun `B puts the carried mod back without saving`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b", "c"), enabled = listOf("a", "b", "c"))
        val vm = loaded(repo)
        vm.onIntent(ModsIntent.SelectMod("c"))

        press(vm, KeyEvent.KEYCODE_BUTTON_Y)
        press(vm, KeyEvent.KEYCODE_DPAD_LEFT)
        assertEquals(listOf("a", "c", "b"), vm.onNames())
        assertTrue(press(vm, KeyEvent.KEYCODE_BUTTON_B))

        assertNull(vm.state.value.carrying)
        assertEquals(listOf("a", "b", "c"), vm.onNames())
        assertTrue(repo.saves.isEmpty())
    }

    @Test
    fun `while carrying, up, down and X stay put and B is not a back press`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a", "b"), enabled = listOf("a", "b")))
        press(vm, KeyEvent.KEYCODE_BUTTON_Y)
        val state = vm.state.value

        listOf(KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_BUTTON_X).forEach {
            assertEquals(LoadoutKeyResult.Swallow, LoadoutKeys.resolve(it, down = true, repeatCount = 0, state = state))
        }
        assertEquals(
            LoadoutKeyResult.Send(ModsIntent.CancelCarry),
            LoadoutKeys.resolve(KeyEvent.KEYCODE_BUTTON_B, down = true, repeatCount = 0, state = state),
        )
    }

    @Test
    fun `without a carried mod, A, B and the D-pad pass to focus`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a"), enabled = listOf("a")))
        val state = vm.state.value

        listOf(
            KeyEvent.KEYCODE_BUTTON_A,
            KeyEvent.KEYCODE_BUTTON_B,
            KeyEvent.KEYCODE_DPAD_LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT,
        ).forEach {
            assertEquals(LoadoutKeyResult.Pass, LoadoutKeys.resolve(it, down = true, repeatCount = 0, state = state))
        }
    }

    @Test
    fun `Y on a mod that is off picks nothing up`() = runTest(dispatcher) {
        val vm = loaded(FakeModRepository(listOf("a", "b"), enabled = listOf("a")))
        vm.onIntent(ModsIntent.SelectMod("b"))

        press(vm, KeyEvent.KEYCODE_BUTTON_Y)

        assertNull(vm.state.value.carrying)
    }

    @Test
    fun `Play while carrying drops the mod first, then plays`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b"), enabled = listOf("a", "b"))
        val vm = loaded(repo)
        vm.onIntent(ModsIntent.PickUp("a"))
        vm.onIntent(ModsIntent.MoveCarried(1))

        vm.onIntent(ModsIntent.Play)
        advanceUntilIdle()

        assertNull(vm.state.value.carrying)
        assertEquals(listOf("b", "a"), repo.enabled)
    }

    @Test
    fun `selection and toggles wait while a mod is carried`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b", "c"), enabled = listOf("a", "b"))
        val vm = loaded(repo)
        vm.onIntent(ModsIntent.PickUp("a"))

        vm.onIntent(ModsIntent.SelectMod("c"))
        vm.onIntent(ModsIntent.Toggle("c"))
        advanceUntilIdle()

        assertEquals("a", vm.state.value.showcased?.name)
        assertEquals(listOf("a", "b"), repo.enabled)
    }

    @Test
    fun `a deck drag puts the mod at its new place in the load order`() = runTest(dispatcher) {
        val repo = FakeModRepository(listOf("a", "b", "c", "d"), enabled = listOf("a", "b", "c"))
        val vm = loaded(repo)

        vm.onIntent(ModsIntent.MoveTo("c", 0))
        advanceUntilIdle()
        assertEquals(listOf("c", "a", "b"), repo.enabled)

        vm.onIntent(ModsIntent.MoveTo("c", 99))
        advanceUntilIdle()
        assertEquals(listOf("a", "b", "c"), repo.enabled)

        vm.onIntent(ModsIntent.MoveTo("d", 0))
        advanceUntilIdle()
        assertEquals(listOf("a", "b", "c"), repo.enabled)
        assertEquals(2, repo.saves.size)
    }
}
