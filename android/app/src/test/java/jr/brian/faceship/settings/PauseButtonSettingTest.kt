package jr.brian.faceship.settings

import jr.brian.faceship.drivers.FakeDriverStoreRepository
import jr.brian.faceship.themeart.FakeThemeArtRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PauseButtonSettingTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()

    private fun repository() = PrefsSettingsRepository(lazyOf(prefs), dispatcher)

    private fun viewModel() = SettingsViewModel(repository(), FakeGameDataRepository(), FakeThemeArtRepository(), FakeDriverStoreRepository())

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `the pause button shows by default`() = runTest(dispatcher) {
        assertTrue(repository().settings.first().showPauseButton)
        assertTrue(SettingsUiState().showPauseButton)
    }

    @Test
    fun `hide survives a new repository and the game reads the same key`() = runTest(dispatcher) {
        assertTrue(repository().setShowPauseButton(false).isSuccess)

        assertFalse(repository().settings.first().showPauseButton)
        assertFalse(prefs.getBoolean(PrefsSettingsRepository.KEY_SHOW_PAUSE_BUTTON, true))

        assertTrue(repository().setShowPauseButton(true).isSuccess)
        assertTrue(repository().settings.first().showPauseButton)
    }

    @Test
    fun `a failed save keeps the button shown`() = runTest(dispatcher) {
        prefs.failCommits = true
        val repository = repository()

        assertTrue(repository.setShowPauseButton(false).isFailure)
        assertTrue(repository.settings.first().showPauseButton)
    }

    @Test
    fun `the switch saves the choice`() = runTest(dispatcher) {
        val vm = viewModel()
        assertTrue(vm.state.value.showPauseButton)

        vm.onIntent(SettingsIntent.SetShowPauseButton(false))
        assertFalse(vm.state.value.showPauseButton)
        assertFalse(viewModel().state.value.showPauseButton)

        vm.onIntent(SettingsIntent.SetShowPauseButton(true))
        assertTrue(vm.state.value.showPauseButton)
    }
}
