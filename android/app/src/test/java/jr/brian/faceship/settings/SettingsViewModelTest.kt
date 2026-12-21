package jr.brian.faceship.settings

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class SettingsViewModelTest {

    private val dispatcher = UnconfinedTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `the switch follows what is saved`() = runTest(dispatcher) {
        val prefs = FakeSharedPreferences()
        val vm = SettingsViewModel(PrefsSettingsRepository(lazyOf(prefs), dispatcher))
        assertEquals(true, vm.state.value.animateStars)

        vm.onIntent(SettingsIntent.SetAnimateStars(false))
        assertEquals(false, vm.state.value.animateStars)

        // A second screen's view model sees the same value.
        assertEquals(false, SettingsViewModel(PrefsSettingsRepository(lazyOf(prefs), dispatcher)).state.value.animateStars)
    }

    @Test
    fun `moving the ship saves it clamped and reset puts it back`() = runTest(dispatcher) {
        val prefs = FakeSharedPreferences()
        val vm = SettingsViewModel(PrefsSettingsRepository(lazyOf(prefs), dispatcher))
        assertNull(vm.state.value.shipPosition)

        vm.onIntent(SettingsIntent.MoveShip(0.3f, 1.4f))
        assertEquals(ShipPosition(0.3f, 1f), vm.state.value.shipPosition)
        assertEquals(
            ShipPosition(0.3f, 1f),
            SettingsViewModel(PrefsSettingsRepository(lazyOf(prefs), dispatcher)).state.value.shipPosition,
        )

        vm.onIntent(SettingsIntent.ResetShipPosition)
        assertNull(vm.state.value.shipPosition)
    }

    @Test
    fun `a move that is not a number changes nothing`() = runTest(dispatcher) {
        val vm = SettingsViewModel(PrefsSettingsRepository(lazyOf(FakeSharedPreferences()), dispatcher))
        vm.onIntent(SettingsIntent.MoveShip(0.5f, 0.5f))

        vm.onIntent(SettingsIntent.MoveShip(Float.NaN, Float.NaN))
        assertEquals(ShipPosition(0.5f, 0.5f), vm.state.value.shipPosition)
    }
}
