package jr.brian.faceship.settings

import jr.brian.faceship.drivers.ActiveDriver
import jr.brian.faceship.drivers.DriverPackageException
import jr.brian.faceship.drivers.DriverPackageProblem
import jr.brian.faceship.drivers.DriverStartupCrash
import jr.brian.faceship.drivers.DriverStoreState
import jr.brian.faceship.drivers.FakeDriverStoreRepository
import jr.brian.faceship.drivers.SYSTEM_DRIVER
import jr.brian.faceship.drivers.StartupCrashKind
import jr.brian.faceship.drivers.StoredDriver
import jr.brian.faceship.themeart.FakeThemeArtRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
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
class SettingsViewModelTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()
    private val gameData = FakeGameDataRepository()

    private val themeArt = FakeThemeArtRepository()
    private val drivers = FakeDriverStoreRepository()

    private fun viewModel() = SettingsViewModel(PrefsSettingsRepository(lazyOf(prefs), dispatcher), gameData, themeArt, drivers)

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun `Galaxy can be chosen only once the game files are found`() = runTest(dispatcher) {
        gameData.status = FakeGameDataRepository.status().copy(gameFiles = GameFolder(present = false, path = "extracted"))
        val vm = viewModel()
        assertFalse(vm.state.value.canChoose(ThemeChoice.Galaxy))
        assertTrue(vm.state.value.canChoose(ThemeChoice.Oled))

        vm.onIntent(SettingsIntent.SetTheme(ThemeChoice.Galaxy))
        assertEquals(ThemeChoice.Observatory, vm.state.value.theme)

        gameData.status = FakeGameDataRepository.status()
        vm.onIntent(SettingsIntent.Refresh)
        assertTrue(vm.state.value.canChoose(ThemeChoice.Galaxy))
        vm.onIntent(SettingsIntent.SetTheme(ThemeChoice.Galaxy))
        assertEquals(ThemeChoice.Galaxy, vm.state.value.theme)
        assertEquals(ThemeChoice.Galaxy, viewModel().state.value.theme)
    }

    @Test
    fun `the switch follows what is saved`() = runTest(dispatcher) {
        val vm = viewModel()
        assertEquals(true, vm.state.value.animateStars)

        vm.onIntent(SettingsIntent.SetAnimateStars(false))
        assertEquals(false, vm.state.value.animateStars)

        // A second screen's view model sees the same value.
        assertEquals(false, viewModel().state.value.animateStars)
    }

    @Test
    fun `moving the ship saves it clamped and reset puts it back`() = runTest(dispatcher) {
        val vm = viewModel()
        assertNull(vm.state.value.shipPosition)

        vm.onIntent(SettingsIntent.MoveShip(0.3f, 1.4f))
        assertEquals(ShipPosition(0.3f, 1f), vm.state.value.shipPosition)
        assertEquals(ShipPosition(0.3f, 1f), viewModel().state.value.shipPosition)

        vm.onIntent(SettingsIntent.ResetShipPosition)
        assertNull(vm.state.value.shipPosition)
    }

    @Test
    fun `choosing a ship size saves it and keeps the spot`() = runTest(dispatcher) {
        val vm = viewModel()
        assertEquals(ShipSize.Large, vm.state.value.shipSize)
        vm.onIntent(SettingsIntent.MoveShip(1f, 1f))

        vm.onIntent(SettingsIntent.SetShipSize(ShipSize.Small))
        assertEquals(ShipSize.Small, vm.state.value.shipSize)
        assertEquals(ShipSize.Small, viewModel().state.value.shipSize)
        assertEquals(ShipPosition(1f, 1f), vm.state.value.shipPosition)
    }

    @Test
    fun `a move that is not a number changes nothing`() = runTest(dispatcher) {
        val vm = viewModel()
        vm.onIntent(SettingsIntent.MoveShip(0.5f, 0.5f))

        vm.onIntent(SettingsIntent.MoveShip(Float.NaN, Float.NaN))
        assertEquals(ShipPosition(0.5f, 0.5f), vm.state.value.shipPosition)
    }

    @Test
    fun `the files are looked at as it starts and on refresh`() = runTest(dispatcher) {
        val vm = viewModel()
        assertEquals(gameData.status, vm.state.value.files)

        gameData.status = FakeGameDataRepository.status(reports = emptyList())
        vm.onIntent(SettingsIntent.Refresh)
        assertEquals(emptyList<CrashReportFile>(), vm.state.value.files?.crashReports)
    }

    @Test
    fun `files that can't be read say so and keep the last look`() = runTest(dispatcher) {
        val vm = viewModel()
        gameData.failStatus = true

        vm.onIntent(SettingsIntent.Refresh)
        assertTrue(vm.state.value.filesFailed)
        assertEquals(FakeGameDataRepository.status(), vm.state.value.files)

        gameData.failStatus = false
        vm.onIntent(SettingsIntent.Refresh)
        assertFalse(vm.state.value.filesFailed)
    }

    @Test
    fun `choosing a driver selects it in the store and shows it in use`() = runTest(dispatcher) {
        drivers.state = DriverStoreState(drivers = listOf(TURNIP), active = ActiveDriver.Custom(TURNIP), crash = DriverStartupCrash(TURNIP.id, 1L, StartupCrashKind.NativeCrash))
        val vm = viewModel()
        assertEquals(TURNIP, vm.state.value.drivers?.crashedWith)
        // A crash doesn't set the chosen driver aside: it stays in use and Play asks.
        assertEquals(TURNIP, vm.state.value.drivers?.inUse)

        vm.onIntent(SettingsIntent.SelectDriver(TURNIP.id))
        assertEquals(TURNIP, vm.state.value.drivers?.inUse)
        assertNull(vm.state.value.drivers?.crash)
        assertNull(vm.state.value.drivers?.crashedWith)

        vm.onIntent(SettingsIntent.SelectDriver(SYSTEM_DRIVER))
        assertEquals(listOf(TURNIP.id, SYSTEM_DRIVER), drivers.selected)
        assertNull(vm.state.value.drivers?.inUse)
    }

    @Test
    fun `back on Home after a crash with the driver, Settings shows it without a visit`() = runTest(dispatcher) {
        val chosen = DriverStoreState(drivers = listOf(TURNIP), active = ActiveDriver.Custom(TURNIP))
        drivers.state = chosen
        val vm = viewModel()
        assertNull(vm.state.value.drivers?.crashedWith)

        // The game crashed meanwhile; the store reads it only when looked at again.
        drivers.state = chosen.copy(crash = DriverStartupCrash(TURNIP.id, 2L, StartupCrashKind.Crash))
        vm.onIntent(SettingsIntent.Resumed)

        assertEquals(TURNIP, vm.state.value.drivers?.crashedWith)
    }

    @Test
    fun `a start the system hasn't recorded yet is looked at again shortly`() = runTest(dispatcher) {
        val chosen = DriverStoreState(drivers = listOf(TURNIP), active = ActiveDriver.Custom(TURNIP))
        drivers.state = chosen.copy(startPending = true)
        val vm = viewModel()
        vm.onIntent(SettingsIntent.Resumed)
        assertNull(vm.state.value.drivers?.crashedWith)

        drivers.state = chosen.copy(crash = DriverStartupCrash(TURNIP.id, 2L, StartupCrashKind.NativeCrash, 11))
        advanceTimeBy(PENDING_START_RETRY_MS + 1)

        assertEquals(TURNIP, vm.state.value.drivers?.crashedWith)
    }

    @Test
    fun `a start that stays unsettled (the game still running) stops being looked at`() = runTest(dispatcher) {
        val chosen = DriverStoreState(drivers = listOf(TURNIP), active = ActiveDriver.Custom(TURNIP), startPending = true)
        drivers.state = chosen
        val vm = viewModel()
        vm.onIntent(SettingsIntent.Resumed)
        advanceTimeBy(PENDING_START_RETRY_MS * (PENDING_START_RETRIES + 2))

        drivers.state = chosen.copy(crash = DriverStartupCrash(TURNIP.id, 2L, StartupCrashKind.Crash))
        advanceTimeBy(PENDING_START_RETRY_MS * 2)
        assertNull(vm.state.value.drivers?.crashedWith)
    }

    @Test
    fun `using the folder package imports and selects it`() = runTest(dispatcher) {
        drivers.folderPackage = TURNIP
        val vm = viewModel()
        assertNull(vm.state.value.drivers?.inUse)

        vm.onIntent(SettingsIntent.UseDriverFolderPackage)
        assertEquals(TURNIP, vm.state.value.drivers?.inUse)
    }

    @Test
    fun `delete asks first and deletes on the second press`() = runTest(dispatcher) {
        val vm = viewModel()
        val name = FakeGameDataRepository.REPORT

        vm.onIntent(SettingsIntent.DeleteCrashReport(name))
        assertEquals(name, vm.state.value.confirmDelete)
        assertTrue(gameData.deleted.isEmpty())

        vm.onIntent(SettingsIntent.DeleteCrashReport(name))
        assertEquals(listOf(name), gameData.deleted)
        assertNull(vm.state.value.confirmDelete)
        assertEquals(emptyList<CrashReportFile>(), vm.state.value.files?.crashReports)
    }

    @Test
    fun `anything else in between cancels the delete`() = runTest(dispatcher) {
        val vm = viewModel()
        val name = FakeGameDataRepository.REPORT

        vm.onIntent(SettingsIntent.DeleteCrashReport(name))
        vm.onIntent(SettingsIntent.Refresh)
        assertNull(vm.state.value.confirmDelete)

        vm.onIntent(SettingsIntent.DeleteCrashReport(name))
        assertTrue(gameData.deleted.isEmpty())
    }

    @Test
    fun `a failed delete shows a notice`() = runTest(dispatcher) {
        val vm = viewModel()
        gameData.failDelete = true
        val name = FakeGameDataRepository.REPORT

        vm.onIntent(SettingsIntent.DeleteCrashReport(name))
        vm.onIntent(SettingsIntent.DeleteCrashReport(name))
        assertEquals(SettingsNotice.DeleteFailed, vm.state.value.notice)
    }

    @Test
    fun `share hands the report to the share sheet once`() = runTest(dispatcher) {
        val vm = viewModel()

        vm.onIntent(SettingsIntent.ShareCrashReport(FakeGameDataRepository.REPORT))
        val effect = vm.effects.first()
        assertEquals(
            SettingsEffect.Share(ShareTarget("content://test/${FakeGameDataRepository.REPORT}", "text/plain")),
            effect,
        )
        assertNull(vm.state.value.notice)
    }

    @Test
    fun `a failed share shows a notice`() = runTest(dispatcher) {
        val vm = viewModel()
        gameData.failShare = true

        vm.onIntent(SettingsIntent.ShareCrashReport(FakeGameDataRepository.REPORT))
        assertEquals(SettingsNotice.ShareFailed, vm.state.value.notice)
    }

    @Test
    fun `the second screen switch saves and both screens follow it`() = runTest(dispatcher) {
        val vm = viewModel()
        assertTrue(vm.state.value.useSecondScreen)
        assertTrue(vm.useSecondScreen.first())

        vm.onIntent(SettingsIntent.SetUseSecondScreen(false))
        assertFalse(vm.state.value.useSecondScreen)
        assertFalse(vm.useSecondScreen.first())
        assertFalse(viewModel().state.value.useSecondScreen)
    }

    @Test
    fun `the screens section shows only while a second display is there`() = runTest(dispatcher) {
        val vm = viewModel()
        assertFalse(vm.state.value.hasSecondScreen)

        vm.onIntent(SettingsIntent.SecondScreenPresent(true))
        assertTrue(vm.state.value.hasSecondScreen)

        vm.onIntent(SettingsIntent.SecondScreenPresent(false))
        assertFalse(vm.state.value.hasSecondScreen)
    }

    @Test
    fun `a display change keeps a pending delete confirmation`() = runTest(dispatcher) {
        val vm = viewModel()
        vm.onIntent(SettingsIntent.DeleteCrashReport(FakeGameDataRepository.REPORT))

        vm.onIntent(SettingsIntent.SecondScreenPresent(true))
        assertEquals(FakeGameDataRepository.REPORT, vm.state.value.confirmDelete)
    }

    @Test
    fun `flipping the second screen switch keeps focus on it both ways until the showcase is done`() = runTest(dispatcher) {
        val vm = viewModel()
        assertFalse(vm.state.value.refocusScreenSwitch)

        vm.onIntent(SettingsIntent.SetUseSecondScreen(false))
        assertTrue(vm.state.value.refocusScreenSwitch)
        // The saved value changing (the layout flip) does not spend it; only the showcase does.
        assertFalse(vm.useSecondScreen.first())
        assertTrue(vm.state.value.refocusScreenSwitch)

        vm.onIntent(SettingsIntent.ScreenSwitchRefocusDone)
        assertFalse(vm.state.value.refocusScreenSwitch)

        vm.onIntent(SettingsIntent.SetUseSecondScreen(true))
        assertTrue(vm.state.value.refocusScreenSwitch)
        assertTrue(vm.useSecondScreen.first())
    }

    @Test
    fun `other settings do not move focus to the second screen switch`() = runTest(dispatcher) {
        val vm = viewModel()
        vm.onIntent(SettingsIntent.SetAnimateStars(false))
        vm.onIntent(SettingsIntent.SelectDriver(SYSTEM_DRIVER))
        vm.onIntent(SettingsIntent.SecondScreenPresent(true))
        vm.onIntent(SettingsIntent.Refresh)

        assertFalse(vm.state.value.refocusScreenSwitch)
    }

    @Test
    fun `only the showcase that focuses the switch spends the request, not looking again or displays coming and going`() =
        runTest(dispatcher) {
            val vm = viewModel()
            vm.onIntent(SettingsIntent.SecondScreenPresent(true))
            vm.onIntent(SettingsIntent.SetUseSecondScreen(false))

            vm.onIntent(SettingsIntent.Refresh)
            vm.onIntent(SettingsIntent.SecondScreenPresent(true))
            vm.onIntent(SettingsIntent.SetAnimateStars(false))
            assertTrue(vm.state.value.refocusScreenSwitch)
            assertEquals(SettingsStartFocus.ScreenSwitch, vm.state.value.startFocus)

            vm.onIntent(SettingsIntent.ScreenSwitchRefocusDone)
            assertEquals(SettingsStartFocus.FirstRow, vm.state.value.startFocus)
        }

    @Test
    fun `a new showcase starts on the first row unless the switch is pending and shown`() {
        assertEquals(SettingsStartFocus.FirstRow, SettingsUiState(hasSecondScreen = true).startFocus)
        assertEquals(
            SettingsStartFocus.ScreenSwitch,
            SettingsUiState(hasSecondScreen = true, refocusScreenSwitch = true).startFocus,
        )
        // No second display: the switch isn't there to take focus.
        assertEquals(SettingsStartFocus.FirstRow, SettingsUiState(refocusScreenSwitch = true).startFocus)
    }

    @Test
    fun `a switch flip that is not saved leaves nothing pending`() = runTest(dispatcher) {
        prefs.failCommits = true
        val vm = viewModel()

        vm.onIntent(SettingsIntent.SetUseSecondScreen(false))
        assertFalse(vm.state.value.refocusScreenSwitch)
    }

    @Test
    fun `spending the switch focus keeps a pending delete confirmation`() = runTest(dispatcher) {
        val vm = viewModel()
        vm.onIntent(SettingsIntent.DeleteCrashReport(FakeGameDataRepository.REPORT))

        vm.onIntent(SettingsIntent.ScreenSwitchRefocusDone)
        assertEquals(FakeGameDataRepository.REPORT, vm.state.value.confirmDelete)
    }

    @Test
    fun `Import driver opens the file picker`() = runTest(dispatcher) {
        val vm = viewModel()

        vm.onIntent(SettingsIntent.ImportDriver)

        assertEquals(SettingsEffect.PickDriverZip, vm.effects.first())
    }

    @Test
    fun `a picked driver zip is put in use and says so`() = runTest(dispatcher) {
        drivers.zipPackage = Result.success(TURNIP)
        val vm = viewModel()

        vm.onIntent(SettingsIntent.DriverZipPicked("content://picked/turnip.zip"))

        assertEquals(listOf("content://picked/turnip.zip"), drivers.zipUris)
        assertEquals(DriverImport.InUse("Mesa Turnip"), vm.state.value.driverImport)
        assertEquals(ActiveDriver.Custom(TURNIP), vm.state.value.drivers?.active)
    }

    @Test
    fun `a refused driver zip shows why and another choice clears it`() = runTest(dispatcher) {
        drivers.zipPackage = Result.failure(DriverPackageException(DriverPackageProblem.NoMeta, "no meta"))
        val vm = viewModel()

        vm.onIntent(SettingsIntent.DriverZipPicked("content://picked/notes.zip"))
        assertEquals(DriverImport.Failed(DriverPackageProblem.NoMeta), vm.state.value.driverImport)

        vm.onIntent(SettingsIntent.SelectDriver(SYSTEM_DRIVER))
        assertNull(vm.state.value.driverImport)
    }

    @Test
    fun `a canceled picker changes nothing`() = runTest(dispatcher) {
        val vm = viewModel()

        vm.onIntent(SettingsIntent.DriverZipPicked(null))

        assertTrue(drivers.zipUris.isEmpty())
        assertNull(vm.state.value.driverImport)
    }

    private companion object {
        val TURNIP = StoredDriver(
            id = "mesa-turnip",
            name = "Mesa Turnip",
            libraryName = "libvulkan_freedreno.so",
            driverVersion = null,
            packageVersion = null,
            sha256 = "00",
            importedAtMillis = 1L,
        )
    }
}
