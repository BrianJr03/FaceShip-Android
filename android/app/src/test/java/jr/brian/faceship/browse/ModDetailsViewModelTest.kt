package jr.brian.faceship.browse

import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.RAR_ID
import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.ZIP_ID
import jr.brian.faceship.home.FakeModRepository
import jr.brian.faceship.mods.CoverRepository
import jr.brian.faceship.mods.GbInstallState
import jr.brian.faceship.mods.GbScreenshot
import jr.brian.faceship.mods.ModBridgeException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ModDetailsViewModelTest {

    private val dispatcher = StandardTestDispatcher()
    private val repository = FakeGameBananaRepository()
    private val mods = FakeModRepository()
    private var online = true

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.opened(): ModDetailsViewModel = ModDetailsViewModel(repository, mods, network = { online }).also {
        it.onIntent(ModDetailsIntent.Open(FakeGameBananaRepository.mod(7)))
        advanceUntilIdle()
    }

    private fun ModDetailsViewModel.install() = state.value.install

    @Test
    fun `opens and loads the page`() = runTest(dispatcher) {
        val vm = opened()

        assertTrue(vm.state.value.open)
        assertFalse(vm.state.value.loading)
        assertEquals(7L, vm.state.value.details?.id)
    }

    @Test
    fun `a failed page retries`() = runTest(dispatcher) {
        repository.failDetails = true
        val vm = opened()
        assertEquals(BrowseProblem.Error("no page"), vm.state.value.problem)

        repository.failDetails = false
        vm.onIntent(ModDetailsIntent.Retry)
        advanceUntilIdle()

        assertNull(vm.state.value.problem)
        assertNotNull(vm.state.value.details)
    }

    @Test
    fun `offline page`() = runTest(dispatcher) {
        online = false
        val vm = opened()

        assertEquals(BrowseProblem.Offline, vm.state.value.problem)
    }

    @Test
    fun `install goes through download and install to installed`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        assertEquals(InstallStatus.Downloading(ZIP_ID, 0, 1000), vm.install())
        assertTrue(vm.state.value.installing)

        repository.installSteps.send(GbInstallState.Downloading(500, 1000))
        advanceUntilIdle()
        assertEquals(0.5f, (vm.install() as InstallStatus.Downloading).progress)

        repository.installSteps.send(GbInstallState.Installing)
        advanceUntilIdle()
        assertEquals(InstallStatus.Installing(ZIP_ID), vm.install())

        repository.installSteps.send(GbInstallState.Installed(listOf("mod 7")))
        repository.installSteps.close()
        advanceUntilIdle()
        assertEquals(InstallStatus.Installed(ZIP_ID, listOf("mod 7")), vm.install())
        assertFalse(vm.state.value.installing)
    }

    @Test
    fun `a mod installed already says Update and is updated in place`() = runTest(dispatcher) {
        mods.folders += "mod 7"
        val vm = opened()
        assertFalse((vm.state.value.deckCard as DeckCard.Ready).update)

        vm.onIntent(ModDetailsIntent.RefreshInstalled)
        advanceUntilIdle()
        assertTrue((vm.state.value.deckCard as DeckCard.Ready).update)

        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        advanceUntilIdle()
        assertEquals(listOf<String?>("mod 7"), repository.updates)
    }

    @Test
    fun `a new mod installs without update and says Update once installed`() = runTest(dispatcher) {
        mods.installResult = Result.success(listOf("mod 7"))
        val vm = opened()
        vm.onIntent(ModDetailsIntent.RefreshInstalled)
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        advanceUntilIdle()
        assertEquals(listOf<String?>(null), repository.updates)

        mods.folders += "mod 7"
        repository.installSteps.send(GbInstallState.Installed(listOf("mod 7")))
        advanceUntilIdle()
        assertTrue(vm.state.value.installed.has(FakeGameBananaRepository.mod(7)))
    }

    @Test
    fun `a file that does not install is never sent`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(RAR_ID))
        advanceUntilIdle()

        assertEquals(0, repository.installs)
        assertEquals(InstallStatus.Idle, vm.install())
    }

    @Test
    fun `a second install while one runs is ignored`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        advanceUntilIdle()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        advanceUntilIdle()

        assertEquals(1, repository.installs)
    }

    @Test
    fun `cancel stops the download`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        repository.installSteps.send(GbInstallState.Downloading(100, 1000))
        advanceUntilIdle()

        vm.onIntent(ModDetailsIntent.CancelInstall)
        advanceUntilIdle()

        assertEquals(InstallStatus.Canceled(ZIP_ID), vm.install())
        assertTrue(repository.installCanceled)
    }

    @Test
    fun `closing stops the download and clears the page`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        advanceUntilIdle()

        vm.onIntent(ModDetailsIntent.Close)
        advanceUntilIdle()

        assertFalse(vm.state.value.open)
        assertTrue(repository.installCanceled)
    }

    @Test
    fun `a failed install says why and can be tried again`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        repository.installSteps.send(GbInstallState.Failed(ModBridgeException("md5 mismatch")))
        repository.installSteps.close()
        advanceUntilIdle()

        assertEquals(InstallStatus.Failed(ZIP_ID, BrowseProblem.Error("md5 mismatch")), vm.install())

        repository.installSteps = Channel(Channel.UNLIMITED)
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        advanceUntilIdle()
        assertEquals(2, repository.installs)
    }

    @Test
    fun `a failed install while offline says offline`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        online = false
        repository.installSteps.send(GbInstallState.Failed(ModBridgeException("connection reset")))
        advanceUntilIdle()

        assertEquals(InstallStatus.Failed(ZIP_ID, BrowseProblem.Offline), vm.install())
    }

    @Test
    fun `an archive with no mods is reported`() = runTest(dispatcher) {
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        repository.installSteps.send(GbInstallState.Installed(emptyList()))
        advanceUntilIdle()

        assertEquals(InstallStatus.NoMods(ZIP_ID), vm.install())
    }

    private val saved = mutableListOf<Pair<List<String>, String?>>()

    private val recordingCovers = object : CoverRepository {
        override suspend fun covers(mods: List<String>): Map<String, String> = emptyMap()
        override suspend fun gameBananaIds(mods: List<String>): Map<String, Long> = emptyMap()
        override suspend fun saveInstalled(folders: List<String>, modId: Long, imageUrl: String?) {
            saved += folders to imageUrl
        }
        override suspend fun backfill(mods: List<String>): Map<String, String> = emptyMap()
    }

    /** Installs mod 7 over its folder, on when [on], with the page's cover changed since it was opened. */
    private suspend fun TestScope.updated(on: Boolean): ModDetailsViewModel {
        mods.folders += "mod 7"
        if (on) mods.setEnabledMods(listOf("mod 7"))
        val vm = ModDetailsViewModel(repository, mods, recordingCovers, network = { online })
        vm.onIntent(ModDetailsIntent.Open(FakeGameBananaRepository.mod(7)))
        vm.onIntent(ModDetailsIntent.RefreshInstalled)
        advanceUntilIdle()
        repository.screenshots = listOf(GbScreenshot("small", NEW_COVER, ""))
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        repository.installSteps.send(GbInstallState.Installed(listOf("mod 7")))
        advanceUntilIdle()
        return vm
    }

    @Test
    fun `an update of a mod that is on offers just Play`() = runTest(dispatcher) {
        val vm = updated(on = true)

        assertTrue(vm.state.value.readyToPlay)
        assertTrue(vm.state.value.readyOn)
        assertEquals(listOf(ReadyAnswer.Play, ReadyAnswer.NotNow), readyAnswers(vm.state.value.readyOn))

        vm.onIntent(ModDetailsIntent.DismissReady)
        assertFalse(vm.state.value.readyOn)
    }

    @Test
    fun `an update of a mod that is off keeps Turn on and play`() = runTest(dispatcher) {
        val vm = updated(on = false)

        assertTrue(vm.state.value.readyToPlay)
        assertFalse(vm.state.value.readyOn)
    }

    @Test
    fun `a new install is never on, whatever the saved list says`() = runTest(dispatcher) {
        mods.setEnabledMods(listOf("mod 7"))
        val vm = opened()
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        repository.installSteps.send(GbInstallState.Installed(listOf("mod 7")))
        advanceUntilIdle()

        assertTrue(vm.state.value.readyToPlay)
        assertFalse(vm.state.value.readyOn)
    }

    @Test
    fun `an update asks for the page again and saves its new cover`() = runTest(dispatcher) {
        updated(on = true)

        assertEquals(2, repository.detailsCalls)
        assertEquals(listOf(listOf("mod 7") to NEW_COVER), saved)
    }

    private companion object {
        const val NEW_COVER = "https://images.gamebanana.com/img/ss/mods/new.jpg"
    }
}
