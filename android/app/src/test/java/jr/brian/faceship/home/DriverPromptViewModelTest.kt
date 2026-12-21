package jr.brian.faceship.home

import jr.brian.faceship.drivers.ActiveDriver
import jr.brian.faceship.drivers.DriverStartupCrash
import jr.brian.faceship.drivers.DriverStoreState
import jr.brian.faceship.drivers.FakeDriverStoreRepository
import jr.brian.faceship.drivers.StartupCrashKind
import jr.brian.faceship.drivers.StoredDriver
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class DriverPromptViewModelTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val drivers = FakeDriverStoreRepository()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.started(vm: DriverPromptViewModel): List<DriverPromptEffect> {
        val effects = mutableListOf<DriverPromptEffect>()
        backgroundScope.launch(dispatcher) { vm.effects.toList(effects) }
        return effects
    }

    private fun crashedState() = DriverStoreState(
        drivers = listOf(TURNIP),
        active = ActiveDriver.Custom(TURNIP),
        crash = DriverStartupCrash(TURNIP.id, 1L, StartupCrashKind.NativeCrash, 11),
    )

    @Test
    fun `with no crash Play starts the game at once`() = runTest(dispatcher) {
        drivers.state = DriverStoreState(drivers = listOf(TURNIP), active = ActiveDriver.Custom(TURNIP))
        val vm = DriverPromptViewModel(drivers)
        val effects = started(vm)

        vm.onIntent(DriverPromptIntent.Play(noMods = true))

        assertEquals(listOf(DriverPromptEffect.StartGame(noMods = true, systemDriverOnce = false)), effects)
        assertNull(vm.state.value.prompt)
    }

    @Test
    fun `after a crash Play asks first and starting waits for the answer`() = runTest(dispatcher) {
        drivers.state = crashedState()
        val vm = DriverPromptViewModel(drivers)
        val effects = started(vm)

        vm.onIntent(DriverPromptIntent.Play(noMods = false))

        assertTrue(effects.isEmpty())
        assertEquals(DriverPrompt(TURNIP.name, drivers.state.crash!!, noMods = false), vm.state.value.prompt)
    }

    @Test
    fun `the system driver this time starts with it and keeps the choice`() = runTest(dispatcher) {
        drivers.state = crashedState()
        val vm = DriverPromptViewModel(drivers)
        val effects = started(vm)

        vm.onIntent(DriverPromptIntent.Play(noMods = true))
        vm.onIntent(DriverPromptIntent.UseSystemOnce)

        assertEquals(listOf(DriverPromptEffect.StartGame(noMods = true, systemDriverOnce = true)), effects)
        assertNull(vm.state.value.prompt)
        assertTrue(drivers.selected.isEmpty())
    }

    @Test
    fun `keeping the driver starts with it`() = runTest(dispatcher) {
        drivers.state = crashedState()
        val vm = DriverPromptViewModel(drivers)
        val effects = started(vm)

        vm.onIntent(DriverPromptIntent.Play(noMods = false))
        vm.onIntent(DriverPromptIntent.KeepDriver)

        assertEquals(listOf(DriverPromptEffect.StartGame(noMods = false, systemDriverOnce = false)), effects)
        assertTrue(drivers.selected.isEmpty())
    }

    @Test
    fun `Back closes the question without starting, and the next Play asks again`() = runTest(dispatcher) {
        drivers.state = crashedState()
        val vm = DriverPromptViewModel(drivers)
        val effects = started(vm)

        vm.onIntent(DriverPromptIntent.Play(noMods = false))
        vm.onIntent(DriverPromptIntent.Dismiss)
        assertNull(vm.state.value.prompt)
        assertTrue(effects.isEmpty())

        vm.onIntent(DriverPromptIntent.Play(noMods = false))
        assertEquals(TURNIP.name, vm.state.value.prompt?.driverName)
    }

    @Test
    fun `a crash with a driver no longer chosen asks nothing`() {
        val crash = DriverStartupCrash(TURNIP.id, 1L, StartupCrashKind.Crash)
        assertNull(driverPromptFor(DriverStoreState(drivers = listOf(TURNIP), crash = crash), noMods = false))
        assertNull(driverPromptFor(null, noMods = false))
    }

    private companion object {
        val TURNIP = StoredDriver(
            id = "mesa-turnip-25-1-0",
            name = "Mesa Turnip 25.1.0",
            libraryName = "libvulkan_freedreno.so",
            driverVersion = null,
            packageVersion = null,
            sha256 = "",
            importedAtMillis = 0L,
        )
    }
}
