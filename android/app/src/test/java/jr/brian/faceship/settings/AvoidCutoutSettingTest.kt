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
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class AvoidCutoutSettingTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()
    private val gameData = FakeGameDataRepository()

    private fun repository() = PrefsSettingsRepository(lazyOf(prefs), dispatcher)

    private fun viewModel() = SettingsViewModel(repository(), gameData, FakeThemeArtRepository(), FakeDriverStoreRepository())

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `the cutout is avoided by default`() = runTest(dispatcher) {
        assertTrue(repository().settings.first().avoidCutout)
        assertTrue(SettingsUiState().avoidCutout)
    }

    @Test
    fun `a saved off survives a new repository and the game reads the same key`() = runTest(dispatcher) {
        assertTrue(repository().setAvoidCutout(false).isSuccess)

        assertFalse(repository().settings.first().avoidCutout)
        assertFalse(prefs.getBoolean(PrefsSettingsRepository.KEY_AVOID_CUTOUT, true))
    }

    @Test
    fun `a failed save keeps the cutout avoided`() = runTest(dispatcher) {
        prefs.failCommits = true
        val repository = repository()

        assertTrue(repository.setAvoidCutout(false).isFailure)
        assertTrue(repository.settings.first().avoidCutout)
    }

    @Test
    fun `the switch saves the choice and the screens hear it at once`() = runTest(dispatcher) {
        val vm = viewModel()
        assertTrue(vm.avoidCutout.first())

        vm.onIntent(SettingsIntent.SetAvoidCutout(false))
        assertFalse(vm.state.value.avoidCutout)
        assertFalse(vm.avoidCutout.first())
        assertFalse(viewModel().state.value.avoidCutout)

        vm.onIntent(SettingsIntent.SetAvoidCutout(true))
        assertTrue(vm.avoidCutout.first())
    }

    @Test
    fun `the row shows only where a display has a cutout`() = runTest(dispatcher) {
        val vm = viewModel()
        assertFalse(vm.state.value.hasCutout)
        assertFalse(vm.state.value.showsScreensSection)

        vm.onIntent(SettingsIntent.CutoutPresent(true))
        assertTrue(vm.state.value.hasCutout)
        assertTrue(vm.state.value.showsScreensSection)

        vm.onIntent(SettingsIntent.CutoutPresent(false))
        assertFalse(vm.state.value.showsScreensSection)
    }

    @Test
    fun `the screens section shows for a second display or a cutout`() {
        assertFalse(SettingsUiState(hasSecondScreen = false, hasCutout = false).showsScreensSection)
        assertTrue(SettingsUiState(hasSecondScreen = true, hasCutout = false).showsScreensSection)
        assertTrue(SettingsUiState(hasSecondScreen = false, hasCutout = true).showsScreensSection)
        assertTrue(SettingsUiState(hasSecondScreen = true, hasCutout = true).showsScreensSection)
    }

    @Test
    fun `finding a cutout keeps a pending delete confirmation and the switch focus request`() = runTest(dispatcher) {
        val vm = viewModel()
        vm.onIntent(SettingsIntent.DeleteCrashReport(FakeGameDataRepository.REPORT))

        vm.onIntent(SettingsIntent.CutoutPresent(true))
        assertEquals(FakeGameDataRepository.REPORT, vm.state.value.confirmDelete)
        assertFalse(vm.state.value.refocusScreenSwitch)
    }

    @Test
    fun `turning cutout avoidance off does not move focus to the second screen switch`() = runTest(dispatcher) {
        val vm = viewModel()
        vm.onIntent(SettingsIntent.SecondScreenPresent(true))
        vm.onIntent(SettingsIntent.CutoutPresent(true))

        vm.onIntent(SettingsIntent.SetAvoidCutout(false))
        assertEquals(SettingsStartFocus.FirstRow, vm.state.value.startFocus)
    }
}
