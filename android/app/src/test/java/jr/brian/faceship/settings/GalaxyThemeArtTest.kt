package jr.brian.faceship.settings

import jr.brian.faceship.drivers.FakeDriverStoreRepository
import jr.brian.faceship.themeart.FakeThemeArtRepository
import jr.brian.faceship.themeart.ThemeArt
import jr.brian.faceship.themeart.ThemeArtFailure
import jr.brian.faceship.themeart.ThemeArtState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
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

/** Settings and the home banner driving the Galaxy theme's art. */
@OptIn(ExperimentalCoroutinesApi::class)
class GalaxyThemeArtTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()
    private val gameData = FakeGameDataRepository()
    private val art = ThemeArt(logo = "logo.png", backdrop = "backdrop.png")

    private fun viewModel(themeArt: FakeThemeArtRepository) =
        SettingsViewModel(PrefsSettingsRepository(lazyOf(prefs), dispatcher), gameData, themeArt, FakeDriverStoreRepository())

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `picking Galaxy applies it and builds the art when there is none`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository()
        val vm = viewModel(themeArt)

        vm.onIntent(SettingsIntent.SetTheme(ThemeChoice.Galaxy))
        assertEquals(ThemeChoice.Galaxy, vm.state.value.theme)
        assertEquals(1, themeArt.builds)
        assertTrue(vm.state.value.themeArt is ThemeArtState.Building)
        assertTrue(vm.state.value.showsThemeArtRows)
    }

    @Test
    fun `picking Galaxy with art ready or building builds nothing`() = runTest(dispatcher) {
        val ready = FakeThemeArtRepository(ThemeArtState.Ready(art, partial = false))
        viewModel(ready).onIntent(SettingsIntent.SetTheme(ThemeChoice.Galaxy))
        assertEquals(0, ready.builds)

        val building = FakeThemeArtRepository(ThemeArtState.Building(0.4f))
        viewModel(building).onIntent(SettingsIntent.SetTheme(ThemeChoice.Galaxy))
        assertEquals(0, building.builds)
    }

    @Test
    fun `with game art off Galaxy keeps to its colors`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository()
        val vm = viewModel(themeArt)
        vm.onIntent(SettingsIntent.SetUseGameArt(false))
        assertFalse(vm.state.value.useGameArt)

        vm.onIntent(SettingsIntent.SetTheme(ThemeChoice.Galaxy))
        assertEquals(0, themeArt.builds)

        vm.onIntent(SettingsIntent.SetUseGameArt(true))
        assertEquals(1, themeArt.builds)
        assertTrue(viewModel(FakeThemeArtRepository()).state.value.useGameArt)
    }

    @Test
    fun `use game art is saved next to the theme for the art to read`() = runTest(dispatcher) {
        val repository = PrefsSettingsRepository(lazyOf(prefs), dispatcher)
        val seen = mutableListOf<Boolean>()
        backgroundScope.launch { repository.useGameArt.collect { seen += it } }
        repository.setUseGameArt(false)

        assertEquals(listOf(true, false), seen)
        assertFalse(prefs.getBoolean(PrefsSettingsRepository.KEY_USE_GAME_ART, true))
    }

    @Test
    fun `a watched build ending with art is announced once, a canceled one is not`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository()
        val vm = viewModel(themeArt)
        vm.onIntent(SettingsIntent.SetTheme(ThemeChoice.Galaxy))

        themeArt.state.value = ThemeArtState.Building(0.6f)
        themeArt.state.value = ThemeArtState.Ready(art, partial = false)
        assertEquals(1, vm.state.value.themeArtReadyCount)

        vm.onIntent(SettingsIntent.BuildThemeArt)
        vm.onIntent(SettingsIntent.CancelThemeArt)
        assertEquals(1, themeArt.cancels)
        themeArt.state.value = ThemeArtState.Ready(art, partial = false)
        assertEquals(1, vm.state.value.themeArtReadyCount)
    }

    @Test
    fun `a silent rebuild is not announced`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository(ThemeArtState.Ready(art, partial = false))
        val vm = viewModel(themeArt)
        themeArt.state.value = ThemeArtState.Ready(art.copy(logo = "new.png"), partial = false)
        assertEquals(0, vm.state.value.themeArtReadyCount)
    }

    @Test
    fun `cancel is only sent while building`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository(ThemeArtState.Ready(art, partial = false))
        viewModel(themeArt).onIntent(SettingsIntent.CancelThemeArt)
        assertEquals(0, themeArt.cancels)
    }

    @Test
    fun `retry after a failure builds again`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository(ThemeArtState.Failed(ThemeArtFailure.NOTHING_FOUND))
        val vm = viewModel(themeArt)
        vm.onIntent(SettingsIntent.BuildThemeArt)
        assertEquals(1, themeArt.builds)
        assertTrue(vm.state.value.themeArt is ThemeArtState.Building)
    }

    @Test
    fun `clear asks first with the size, then clears`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository(ThemeArtState.Ready(art, partial = false)).apply { bytes = 2_048L }
        val vm = viewModel(themeArt)

        vm.onIntent(SettingsIntent.ClearThemeArt)
        assertEquals(2_048L, vm.state.value.confirmClearArt)
        assertEquals(0, themeArt.clears)

        vm.onIntent(SettingsIntent.ClearThemeArt)
        assertEquals(1, themeArt.clears)
        assertNull(vm.state.value.confirmClearArt)
        assertEquals(ThemeArtState.None, vm.state.value.themeArt)
    }

    @Test
    fun `another press drops the clear confirmation`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository(ThemeArtState.Ready(art, partial = false))
        val vm = viewModel(themeArt)
        vm.onIntent(SettingsIntent.ClearThemeArt)
        vm.onIntent(SettingsIntent.SecondScreenPresent(true))
        assertEquals(0L, vm.state.value.confirmClearArt)

        vm.onIntent(SettingsIntent.SetAnimateStars(false))
        assertNull(vm.state.value.confirmClearArt)
        vm.onIntent(SettingsIntent.ClearThemeArt)
        assertEquals(0, themeArt.clears)
    }

    @Test
    fun `the banner is offered until dismissed, for good`() = runTest(dispatcher) {
        val vm = viewModel(FakeThemeArtRepository())
        assertTrue(vm.state.value.offersGalaxy)

        vm.onIntent(SettingsIntent.DismissGalaxyBanner)
        assertFalse(vm.state.value.offersGalaxy)
        assertEquals(ThemeChoice.Observatory, vm.state.value.theme)
        assertFalse(viewModel(FakeThemeArtRepository()).state.value.offersGalaxy)
    }

    @Test
    fun `Try it picks Galaxy, builds and the banner stays away`() = runTest(dispatcher) {
        val themeArt = FakeThemeArtRepository()
        val vm = viewModel(themeArt)

        vm.onIntent(SettingsIntent.TryGalaxy)
        assertEquals(ThemeChoice.Galaxy, vm.state.value.theme)
        assertEquals(1, themeArt.builds)
        assertFalse(vm.state.value.offersGalaxy)

        vm.onIntent(SettingsIntent.SetTheme(ThemeChoice.Dawn))
        assertFalse(vm.state.value.offersGalaxy)
    }

    @Test
    fun `Try it looks at the game files when Home found them first`() = runTest(dispatcher) {
        gameData.status = FakeGameDataRepository.status().copy(gameFiles = GameFolder(present = false, path = "extracted"))
        val themeArt = FakeThemeArtRepository()
        val vm = viewModel(themeArt)

        gameData.status = FakeGameDataRepository.status()
        vm.onIntent(SettingsIntent.TryGalaxy)
        assertEquals(ThemeChoice.Galaxy, vm.state.value.theme)
        assertEquals(1, themeArt.builds)
    }

    @Test
    fun `art rows show while Galaxy is in use or art is saved`() = runTest(dispatcher) {
        assertFalse(viewModel(FakeThemeArtRepository()).state.value.showsThemeArtRows)
        val saved = viewModel(FakeThemeArtRepository(ThemeArtState.Ready(art, partial = true)))
        assertTrue(saved.state.value.showsThemeArtRows)
    }
}
