package jr.brian.faceship.settings

import jr.brian.faceship.drivers.FakeDriverStoreRepository
import jr.brian.faceship.themeart.FakeThemeArtRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The Galaxy theme's "Star Pointer on focus" switch. */
@OptIn(ExperimentalCoroutinesApi::class)
class StarPointerSettingTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()

    private fun viewModel() =
        SettingsViewModel(PrefsSettingsRepository(lazyOf(prefs), dispatcher), FakeGameDataRepository(), FakeThemeArtRepository(), FakeDriverStoreRepository())

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `the Star Pointer is on until turned off, and the choice is saved`() = runTest(dispatcher) {
        val vm = viewModel()
        assertTrue(vm.state.value.starPointer)

        vm.onIntent(SettingsIntent.SetStarPointer(false))
        assertFalse(vm.state.value.starPointer)
        assertFalse(prefs.getBoolean(PrefsSettingsRepository.KEY_STAR_POINTER, true))
        assertFalse(viewModel().state.value.starPointer)

        vm.onIntent(SettingsIntent.SetStarPointer(true))
        assertTrue(vm.state.value.starPointer)
    }

    @Test
    fun `the switch shows only while Galaxy is the theme`() {
        assertTrue(SettingsUiState(theme = ThemeChoice.Galaxy).showsStarPointerRow)
        ThemeChoice.entries.filter { it != ThemeChoice.Galaxy }.forEach {
            assertFalse(it.key, SettingsUiState(theme = it).showsStarPointerRow)
        }
    }
}
