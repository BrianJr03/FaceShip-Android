package jr.brian.faceship.settings

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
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
}
