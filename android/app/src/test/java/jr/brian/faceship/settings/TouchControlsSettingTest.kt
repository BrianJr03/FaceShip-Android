package jr.brian.faceship.settings

import jr.brian.faceship.drivers.FakeDriverStoreRepository
import jr.brian.faceship.themeart.FakeThemeArtRepository
import jr.brian.faceship.touch.TouchControlsMode
import jr.brian.faceship.touch.TouchOpacity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class TouchControlsSettingTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()

    private fun repository() = PrefsSettingsRepository(lazyOf(prefs), dispatcher)

    private fun viewModel() = SettingsViewModel(repository(), FakeGameDataRepository(), FakeThemeArtRepository(), FakeDriverStoreRepository())

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `auto at 45 percent by default`() = runTest(dispatcher) {
        val settings = repository().settings.first()
        assertEquals(TouchControlsMode.Auto, settings.touchControls)
        assertEquals(TouchOpacity.DEFAULT, settings.touchOpacity)
        assertEquals(TouchControlsMode.Auto, SettingsUiState().touchControls)
    }

    @Test
    fun `the choices survive a new repository and the game reads the same keys`() = runTest(dispatcher) {
        assertTrue(repository().setTouchControls(TouchControlsMode.Off).isSuccess)
        assertTrue(repository().setTouchOpacity(0.7f).isSuccess)

        val settings = repository().settings.first()
        assertEquals(TouchControlsMode.Off, settings.touchControls)
        assertEquals(0.7f, settings.touchOpacity)
        assertEquals("off", prefs.getString(PrefsSettingsRepository.KEY_TOUCH_CONTROLS, null))
        assertEquals(0.7f, prefs.getFloat(PrefsSettingsRepository.KEY_TOUCH_OPACITY, 0f))
    }

    @Test
    fun `an opacity out of range or between steps is saved in range on a step`() = runTest(dispatcher) {
        repository().setTouchOpacity(5f)
        assertEquals(TouchOpacity.MAX, repository().settings.first().touchOpacity)
        repository().setTouchOpacity(0f)
        assertEquals(TouchOpacity.MIN, repository().settings.first().touchOpacity)
        repository().setTouchOpacity(0.52f)
        assertEquals(0.5f, repository().settings.first().touchOpacity)
        prefs.edit().putFloat(PrefsSettingsRepository.KEY_TOUCH_OPACITY, Float.NaN).commit()
        assertEquals(TouchOpacity.DEFAULT, repository().settings.first().touchOpacity)
    }

    @Test
    fun `an unknown saved mode reads as auto`() = runTest(dispatcher) {
        prefs.edit().putString(PrefsSettingsRepository.KEY_TOUCH_CONTROLS, "sometimes").commit()
        assertEquals(TouchControlsMode.Auto, repository().settings.first().touchControls)
    }

    @Test
    fun `a failed save keeps the choice`() = runTest(dispatcher) {
        prefs.failCommits = true
        val repository = repository()
        assertTrue(repository.setTouchControls(TouchControlsMode.On).isFailure)
        assertEquals(TouchControlsMode.Auto, repository.settings.first().touchControls)
    }

    @Test
    fun `the rows save at once`() = runTest(dispatcher) {
        val vm = viewModel()
        vm.onIntent(SettingsIntent.SetTouchControls(TouchControlsMode.On))
        assertEquals(TouchControlsMode.On, vm.state.value.touchControls)

        vm.onIntent(SettingsIntent.SetTouchOpacity(TouchOpacity.step(vm.state.value.touchOpacity, 1)))
        assertEquals(0.5f, vm.state.value.touchOpacity)
        assertEquals(0.5f, viewModel().state.value.touchOpacity)
    }

    @Test
    fun `the slider steps by five percent and stops at its ends`() {
        assertEquals(0.5f, TouchOpacity.step(0.45f, 1))
        assertEquals(0.4f, TouchOpacity.step(0.45f, -1))
        assertEquals(TouchOpacity.MAX, TouchOpacity.step(TouchOpacity.MAX, 1))
        assertEquals(TouchOpacity.MIN, TouchOpacity.step(TouchOpacity.MIN, -1))
        assertEquals(0f, TouchOpacity.fraction(TouchOpacity.MIN))
        assertEquals(1f, TouchOpacity.fraction(TouchOpacity.MAX))
        assertEquals(0.6f, TouchOpacity.atFraction(0.5f))
        assertEquals(45, TouchOpacity.percent(TouchOpacity.DEFAULT))
    }
}
