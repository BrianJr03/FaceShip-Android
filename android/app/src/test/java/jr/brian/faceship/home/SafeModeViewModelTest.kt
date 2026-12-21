package jr.brian.faceship.home

import jr.brian.faceship.safemode.CrashFile
import jr.brian.faceship.safemode.CrashReport
import jr.brian.faceship.safemode.LastCrash
import jr.brian.faceship.safemode.ProcessExit
import jr.brian.faceship.safemode.ReportView
import jr.brian.faceship.safemode.SafeModeEffect
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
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

@OptIn(ExperimentalCoroutinesApi::class)
class SafeModeViewModelTest {

    private val dispatcher = StandardTestDispatcher()
    private val launch = 1_000_000L
    private val report = "crash-20261214-101500.txt"

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.checked(
        store: FakeSafeModeStore = FakeSafeModeStore(launch = launch, lastMod = "b"),
        crashes: FakeCrashSource = FakeCrashSource(
            reports = listOf(CrashFile(report, launch + 5_000)),
            texts = mapOf(report to "what happened"),
        ),
        clock: FakeClock = FakeClock(now = launch + 60_000),
    ): SafeModeViewModel = SafeModeViewModel(store, crashes, clock).also {
        it.onIntent(SafeModeIntent.Check)
        advanceUntilIdle()
    }

    @Test
    fun `a report newer than the launch shows the crash and the last mod`() = runTest(dispatcher) {
        val vm = checked()

        assertEquals(LastCrash(report, launch + 5_000), vm.state.value.crash)
        assertEquals("b", vm.state.value.lastEnabledMod)
    }

    @Test
    fun `no crash after the launch shows nothing`() = runTest(dispatcher) {
        val vm = checked(crashes = FakeCrashSource(reports = listOf(CrashFile(report, launch - 5_000))))

        assertNull(vm.state.value.crash)
    }

    @Test
    fun `a process crash without a report shows the crash without one`() = runTest(dispatcher) {
        val exit = ProcessExit(FakeCrashSource.GAME_PROCESS, crashed = true, atMillis = launch + 1_000)
        val vm = checked(crashes = FakeCrashSource(exits = listOf(exit)))

        assertEquals(LastCrash(reportName = null, atMillis = launch + 1_000), vm.state.value.crash)
    }

    @Test
    fun `play without mods asks to start with none, and the launch records and clears the crash`() =
        runTest(dispatcher) {
            val store = FakeSafeModeStore(launch = launch)
            val clock = FakeClock(now = launch + 60_000)
            val vm = checked(store = store, clock = clock)
            val effect = async { vm.effects.first() }

            vm.onIntent(SafeModeIntent.Play(noMods = true))
            advanceUntilIdle()
            assertEquals(SafeModeEffect.StartGame(noMods = true), effect.await())

            vm.onIntent(SafeModeIntent.Launching)
            advanceUntilIdle()
            assertEquals(launch + 60_000, store.launch)
            assertNull(vm.state.value.crash)

            vm.onIntent(SafeModeIntent.Check)
            advanceUntilIdle()
            assertNull(vm.state.value.crash)
        }

    @Test
    fun `a play that never launches (Back on the driver question) keeps the crash card`() = runTest(dispatcher) {
        val store = FakeSafeModeStore(launch = launch)
        val vm = checked(store = store, clock = FakeClock(now = launch + 60_000))
        val effect = async { vm.effects.first() }
        val crash = vm.state.value.crash
        assertEquals(LastCrash(report, launch + 5_000), crash)

        vm.onIntent(SafeModeIntent.Play(noMods = false))
        advanceUntilIdle()
        assertEquals(SafeModeEffect.StartGame(noMods = false), effect.await())

        assertEquals(launch, store.launch)
        assertEquals(crash, vm.state.value.crash)
        vm.onIntent(SafeModeIntent.Check)
        advanceUntilIdle()
        assertEquals(crash, vm.state.value.crash)
    }

    @Test
    fun `turning off the last mod asks the mods list and puts the crash behind`() = runTest(dispatcher) {
        val store = FakeSafeModeStore(launch = launch, lastMod = "b")
        val vm = checked(store = store)
        val effect = async { vm.effects.first() }

        vm.onIntent(SafeModeIntent.TurnOffMod("b"))
        advanceUntilIdle()

        assertEquals(SafeModeEffect.TurnOffMod("b"), effect.await())
        assertNull(vm.state.value.crash)
        assertNull(store.launch)
    }

    @Test
    fun `dismiss forgets the launch so the crash stays gone after a resume`() = runTest(dispatcher) {
        val store = FakeSafeModeStore(launch = launch)
        val vm = checked(store = store)

        vm.onIntent(SafeModeIntent.Dismiss)
        advanceUntilIdle()
        vm.onIntent(SafeModeIntent.Check)
        advanceUntilIdle()

        assertNull(vm.state.value.crash)
        assertNull(store.launch)
    }

    @Test
    fun `a check that started before a dismiss can't bring the crash back`() = runTest(dispatcher) {
        val store = FakeSafeModeStore(launch = launch)
        val vm = checked(store = store)

        vm.onIntent(SafeModeIntent.Check)
        vm.onIntent(SafeModeIntent.Dismiss)
        advanceUntilIdle()

        assertNull(vm.state.value.crash)
    }

    @Test
    fun `view report opens its text and close shuts it`() = runTest(dispatcher) {
        val vm = checked()

        vm.onIntent(SafeModeIntent.ViewReport)
        advanceUntilIdle()
        assertEquals(ReportView.Shown(CrashReport(report, "what happened", cut = false)), vm.state.value.report)

        vm.onIntent(SafeModeIntent.CloseReport)
        assertNull(vm.state.value.report)
        assertEquals(report, vm.state.value.crash?.reportName)
    }

    @Test
    fun `a report that can't be read says why`() = runTest(dispatcher) {
        val vm = checked(crashes = FakeCrashSource(reports = listOf(CrashFile(report, launch + 5_000))))

        vm.onIntent(SafeModeIntent.ViewReport)
        advanceUntilIdle()

        val view = vm.state.value.report
        assertTrue(view is ReportView.Failed)
        assertEquals(report, (view as ReportView.Failed).name)
    }

    @Test
    fun `a check only shows the crash and never turns a mod off`() = runTest(dispatcher) {
        val vm = SafeModeViewModel(
            FakeSafeModeStore(launch = launch, lastMod = "b"),
            FakeCrashSource(reports = listOf(CrashFile(report, launch + 5_000))),
            FakeClock(now = launch + 60_000),
        )
        val effects = mutableListOf<SafeModeEffect>()
        backgroundScope.launch { vm.effects.collect { effects += it } }

        vm.onIntent(SafeModeIntent.Check)
        advanceUntilIdle()

        assertEquals(LastCrash(report, launch + 5_000), vm.state.value.crash)
        assertTrue(effects.isEmpty())
    }

    @Test
    fun `keep my mods clears the crash without asking the mods list for anything`() = runTest(dispatcher) {
        val store = FakeSafeModeStore(launch = launch, lastMod = "b")
        val vm = checked(store = store)
        val effects = mutableListOf<SafeModeEffect>()
        backgroundScope.launch { vm.effects.collect { effects += it } }

        vm.onIntent(SafeModeIntent.Dismiss)
        advanceUntilIdle()

        assertNull(vm.state.value.crash)
        assertTrue(effects.isEmpty())
        assertEquals("b", store.lastMod)
    }
}
