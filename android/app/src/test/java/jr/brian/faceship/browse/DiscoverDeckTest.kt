package jr.brian.faceship.browse

import jr.brian.faceship.R
import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.RAR_ID
import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.ZIP_ID
import jr.brian.faceship.home.FakeModRepository
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbFileBlocker
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbInstallState
import jr.brian.faceship.mods.GbSort
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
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

/** Discover on two screens: the deck searches and installs for the card focused on top. */
@OptIn(ExperimentalCoroutinesApi::class)
class DiscoverDeckTest {

    private val dispatcher = StandardTestDispatcher()
    private val repository = FakeGameBananaRepository()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.details(): ModDetailsViewModel =
        ModDetailsViewModel(repository, FakeModRepository(), network = { true }).also { advanceUntilIdle() }

    private fun TestScope.focused(id: Long): ModDetailsViewModel = details().also {
        it.onIntent(ModDetailsIntent.Focus(FakeGameBananaRepository.mod(id)))
        advanceUntilIdle()
    }

    @Test
    fun `typing on the deck keyboard and Search fill the grid`() = runTest(dispatcher) {
        val browse = browseViewModel(repository, FakeNetworkStatus()).also { advanceUntilIdle() }
        "mar".forEach { letter -> browse.onIntent(BrowseIntent.QueryChanged(browse.state.value.query + letter)) }
        browse.onIntent(BrowseIntent.QueryChanged(browse.state.value.query + "x"))
        browse.onIntent(BrowseIntent.QueryChanged(browse.state.value.query.dropLast(1)))
        browse.onIntent(BrowseIntent.Search)
        advanceUntilIdle()

        assertEquals("mar", browse.state.value.searchedQuery)
        assertEquals("mar" to 1, repository.searches.last())
        assertEquals(BrowseStatus.Ready, browse.state.value.status)
    }

    @Test
    fun `the New chip clears the search and lists the newest`() = runTest(dispatcher) {
        val browse = browseViewModel(repository, FakeNetworkStatus()).also { advanceUntilIdle() }
        browse.onIntent(BrowseIntent.QueryChanged("mario"))
        browse.onIntent(BrowseIntent.Search)
        advanceUntilIdle()

        browse.onIntent(BrowseIntent.ShowAll(GbSort.Newest))
        advanceUntilIdle()
        assertEquals("", browse.state.value.query)
        assertEquals("" to 1, repository.searches.last())
        assertEquals(GbSort.Newest, repository.sorts.last())

        browse.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()
        assertEquals("" to 2, repository.searches.last())
        assertEquals(GbSort.Newest, repository.sorts.last())
    }

    @Test
    fun `the deck waits for focus to settle before loading a card's files`() = runTest(dispatcher) {
        val vm = details()
        vm.onIntent(ModDetailsIntent.Focus(FakeGameBananaRepository.mod(1)))
        advanceTimeBy(100)
        vm.onIntent(ModDetailsIntent.Focus(FakeGameBananaRepository.mod(2)))
        assertEquals(DeckCard.Loading(FakeGameBananaRepository.mod(2)), vm.state.value.deckCard)
        advanceUntilIdle()

        assertEquals(1, repository.detailsCalls)
        val card = vm.state.value.deckCard as DeckCard.Ready
        assertEquals(2L, card.details.id)
        assertEquals(ZIP_ID, card.file.id)
    }

    @Test
    fun `Install on the deck installs the focused card's first file`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()

        assertEquals(1, repository.installs)
        assertEquals(InstallStatus.Downloading(ZIP_ID, 0, 1000), vm.state.value.install)
        assertEquals(InstallTarget(3, "mod 3", "file$ZIP_ID"), vm.state.value.installTarget)
    }

    @Test
    fun `the open page wins over the focused card`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.Open(FakeGameBananaRepository.mod(4)))
        advanceUntilIdle()

        assertEquals(4L, (vm.state.value.deckCard as DeckCard.Ready).details.id)
    }

    @Test
    fun `a card with only a blocked file shows why and Install does nothing`() = runTest(dispatcher) {
        repository.blockedMods += 5
        val vm = focused(5)

        val card = vm.state.value.deckCard as DeckCard.Blocked
        assertEquals(RAR_ID, card.file?.id)
        assertEquals(TextRes(R.string.blocker_archived), blockerOf(card.file!!))

        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()
        assertEquals(0, repository.installs)
    }

    @Test
    fun `blockers say why in plain words`() {
        fun blocked(blocker: GbFileBlocker, format: GbArchiveFormat = GbArchiveFormat.ZIP) =
            blockerOf(previewFile(1, "f", format, blocker))

        assertEquals(TextRes(R.string.blocker_empty), blocked(GbFileBlocker.EMPTY))
        assertEquals(TextRes(R.string.blocker_not_clean), blocked(GbFileBlocker.NOT_CLEAN))
        assertEquals(TextRes(R.string.blocker_archived), blocked(GbFileBlocker.ARCHIVED))
        assertEquals(TextRes(R.string.blocker_not_archive), blocked(GbFileBlocker.NOT_ARCHIVE))
        assertEquals(TextRes(R.string.blocker_unknown), blockerOf(previewFile(1, "f", GbArchiveFormat.ZIP).copy(installable = false)))
    }

    @Test
    fun `a finished install offers Turn on and play, which turns the mod on and plays`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        repository.installSteps.send(GbInstallState.Installed(listOf("mod 3")))
        repository.installSteps.close()
        advanceUntilIdle()
        assertTrue(vm.state.value.readyToPlay)
        assertEquals(listOf("mod 3"), vm.state.value.readyFolders)

        val sent = mutableListOf<ModsIntent>()
        answerReady(ReadyAnswer.TurnOnAndPlay, vm.state.value, vm::onIntent, sent::add)

        assertEquals(listOf(ModsIntent.TurnOnNew(listOf("mod 3"), play = true)), sent)
        assertFalse(vm.state.value.readyToPlay)
    }

    @Test
    fun `Turn on skips play and Not now leaves the mod off but reads the list again`() = runTest(dispatcher) {
        val ready = ModDetailsUiState(install = InstallStatus.Installed(ZIP_ID, listOf("a")), readyToPlay = true)
        val sent = mutableListOf<ModsIntent>()
        answerReady(ReadyAnswer.TurnOn, ready, {}, sent::add)
        answerReady(ReadyAnswer.NotNow, ready, {}, sent::add)

        assertEquals(listOf(ModsIntent.TurnOnNew(listOf("a"), play = false), ModsIntent.Refresh), sent)
    }

    @Test
    fun `Play on an updated mod that is on plays with it, and only the off offer has Turn on`() = runTest(dispatcher) {
        val ready = ModDetailsUiState(
            install = InstallStatus.Installed(ZIP_ID, listOf("a")),
            readyToPlay = true,
            readyOn = true,
        )
        val sent = mutableListOf<ModsIntent>()
        answerReady(ReadyAnswer.Play, ready, {}, sent::add)

        assertEquals(listOf(ModsIntent.TurnOnNew(listOf("a"), play = true)), sent)
        assertEquals(ReadyAnswer.Play, readyAnswers(on = true).first())
        assertFalse(ReadyAnswer.TurnOn in readyAnswers(on = true))
        assertEquals(ReadyAnswer.TurnOnAndPlay, readyAnswers(on = false).first())
        assertEquals(R.string.discover_ready_updated_message, readyMessageRes(on = true))
        assertEquals(R.string.discover_ready_message, readyMessageRes(on = false))
    }

    @Test
    fun `closing another mod's page leaves the deck's download running`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        vm.onIntent(ModDetailsIntent.Open(FakeGameBananaRepository.mod(4)))
        advanceUntilIdle()
        assertFalse(vm.state.value.pageDownloading)

        vm.onIntent(ModDetailsIntent.Close)
        advanceUntilIdle()

        assertFalse(repository.installCanceled)
        assertTrue(vm.state.value.installing)
    }

    @Test
    fun `rail focus follows an install from Install to Cancel to the card to the offer`() = runTest(dispatcher) {
        val vm = focused(3)
        assertEquals(DeckCardFocus.Install, vm.state.value.deckCardFocus)

        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()
        assertEquals(DeckCardFocus.Cancel, vm.state.value.deckCardFocus)

        repository.installSteps.send(GbInstallState.Installing)
        advanceUntilIdle()
        assertEquals(DeckCardFocus.Card, vm.state.value.deckCardFocus)

        repository.installSteps.send(GbInstallState.Installed(listOf("mod 3")))
        repository.installSteps.close()
        advanceUntilIdle()
        assertEquals(DeckCardFocus.Offer, vm.state.value.deckCardFocus)

        vm.onIntent(ModDetailsIntent.DismissReady)
        assertEquals(DeckCardFocus.Install, vm.state.value.deckCardFocus)
    }

    @Test
    fun `a failed or canceled install puts rail focus back on Install above its error`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        repository.installSteps.send(GbInstallState.Failed(IllegalStateException("disk full")))
        repository.installSteps.close()
        advanceUntilIdle()
        assertTrue(vm.state.value.install is InstallStatus.Failed)
        assertEquals(DeckCardFocus.Install, vm.state.value.deckCardFocus)

        repository.installSteps = Channel(Channel.UNLIMITED)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()
        vm.onIntent(ModDetailsIntent.CancelInstall)
        advanceUntilIdle()
        assertTrue(vm.state.value.install is InstallStatus.Canceled)
        assertEquals(DeckCardFocus.Install, vm.state.value.deckCardFocus)
    }

    @Test
    fun `a file that fails while unpacking puts rail focus back on Install`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()
        assertEquals(DeckCardFocus.Cancel, vm.state.value.deckCardFocus)
        repository.installSteps.send(GbInstallState.Installing)
        advanceUntilIdle()
        assertEquals(DeckCardFocus.Card, vm.state.value.deckCardFocus)
        repository.installSteps.send(GbInstallState.Failed(IllegalStateException("no riivolution folder")))
        repository.installSteps.close()
        advanceUntilIdle()
        assertTrue(vm.state.value.install is InstallStatus.Failed)
        assertEquals(DeckCardFocus.Install, vm.state.value.deckCardFocus)
    }

    @Test
    fun `a card with no button takes rail focus itself`() = runTest(dispatcher) {
        repository.blockedMods += 5
        assertEquals(DeckCardFocus.Card, focused(5).state.value.deckCardFocus)
        assertEquals(DeckCardFocus.Card, ModDetailsUiState().deckCardFocus)
    }

    @Test
    fun `on a single screen the offer shows only in the showcase, and the rail's card shows the mod`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()
        repository.installSteps.send(GbInstallState.Installed(listOf("mod 3")))
        repository.installSteps.close()
        advanceUntilIdle()

        val state = vm.state.value
        assertTrue(state.readyToPlay)
        assertTrue(state.deckShowsOffer(rail = false))
        assertFalse(state.deckShowsOffer(rail = true))
        assertEquals((state.deckCard as DeckCard.Ready).file.id, state.install.fileId)
        assertTrue(state.install is InstallStatus.Installed)
        // The rail's focus stays put, so the showcase's answer keeps it.
        assertEquals(DeckCardFocus.Offer, state.deckCardFocus)
        val hold = DeckCardFocusHold().apply { onFocusChanged(true) }
        assertFalse(hold.follow(state.deckCardFocus))
    }

    /** What the deck route sends as the list changes. */
    private fun ModDetailsViewModel.sees(browse: BrowseViewModel) =
        onIntent(ModDetailsIntent.Shown(browse.state.value.shownMods.mapTo(HashSet()) { it.id }))

    @Test
    fun `a search that finds nothing drops the focused card from the deck`() = runTest(dispatcher) {
        val browse = browseViewModel(repository, FakeNetworkStatus()).also { advanceUntilIdle() }
        val vm = focused(3)
        vm.sees(browse)
        assertEquals(3L, (vm.state.value.deckCard as DeckCard.Ready).details.id)

        repository.total = 0
        browse.onIntent(BrowseIntent.QueryChanged("zzz"))
        browse.onIntent(BrowseIntent.Search)
        advanceUntilIdle()
        vm.sees(browse)

        assertEquals(BrowseStatus.Empty, browse.state.value.status)
        assertEquals(DeckCard.None, vm.state.value.deckCard)
        assertNull(vm.state.value.focused)
    }

    @Test
    fun `Riivolution only hiding the focused card drops it from the deck`() = runTest(dispatcher) {
        repository.filePerMod = true
        repository.contents[FakeGameBananaRepository.fileOf(3)] = GbFileContents.NotRiivolution
        val browse = browseViewModel(repository, FakeNetworkStatus()).also { advanceUntilIdle() }
        val vm = focused(3)
        vm.sees(browse)
        assertTrue(vm.state.value.deckCard !is DeckCard.None)

        browse.onIntent(BrowseIntent.ToggleRiivolutionOnly)
        advanceUntilIdle()
        vm.sees(browse)

        assertEquals(DeckCard.None, vm.state.value.deckCard)
    }

    @Test
    fun `a card the list still shows stays on the deck`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.Shown(setOf(2L, 3L)))

        assertEquals(3L, (vm.state.value.deckCard as DeckCard.Ready).details.id)
    }

    @Test
    fun `a dropped card's page still loading never brings it back`() = runTest(dispatcher) {
        val vm = details()
        vm.onIntent(ModDetailsIntent.Focus(FakeGameBananaRepository.mod(4)))
        advanceTimeBy(100)
        vm.onIntent(ModDetailsIntent.Shown(emptySet()))
        advanceUntilIdle()

        assertEquals(DeckCard.None, vm.state.value.deckCard)
        assertEquals(0, repository.detailsCalls)
    }

    @Test
    fun `focusing a dropped card again puts it back on the deck`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.Shown(emptySet()))
        vm.onIntent(ModDetailsIntent.Focus(FakeGameBananaRepository.mod(3)))
        advanceUntilIdle()

        assertEquals(3L, (vm.state.value.deckCard as DeckCard.Ready).details.id)
    }

    @Test
    fun `the open page stays on the deck whatever the list shows`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.Open(FakeGameBananaRepository.mod(7)))
        advanceUntilIdle()
        vm.onIntent(ModDetailsIntent.Shown(emptySet()))

        assertEquals(7L, (vm.state.value.deckCard as DeckCard.Ready).details.id)
    }

    @Test
    fun `the offer after an install outlives its card leaving the list`() = runTest(dispatcher) {
        val vm = focused(3)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        repository.installSteps.send(GbInstallState.Installed(listOf("mod 3")))
        repository.installSteps.close()
        advanceUntilIdle()
        vm.onIntent(ModDetailsIntent.Shown(emptySet()))

        val state = vm.state.value
        assertTrue(state.readyToPlay)
        assertTrue(state.deckShowsOffer(rail = false))
        assertEquals("mod 3", state.installTarget?.modName)
        assertEquals(listOf("mod 3"), state.readyFolders)
        assertEquals(DeckCardFocus.Offer, state.deckCardFocus)
    }
}
