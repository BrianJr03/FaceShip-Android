package jr.brian.faceship.browse

import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.ZIP_ID
import jr.brian.faceship.home.FakeModRepository
import jr.brian.faceship.mods.GbFileContents
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** GameBanana's list of a file says before the download whether it is a Riivolution mod. */
@OptIn(ExperimentalCoroutinesApi::class)
class NotRiivolutionTest {

    private val dispatcher = StandardTestDispatcher()
    private val repository = FakeGameBananaRepository()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.details(): ModDetailsViewModel =
        ModDetailsViewModel(repository, FakeModRepository(), network = { true }).also { advanceUntilIdle() }

    private fun ModDetailsViewModel.focus(id: Long) = onIntent(ModDetailsIntent.Focus(FakeGameBananaRepository.mod(id)))

    @Test
    fun `a file that is not a Riivolution mod has no Install on the deck`() = runTest(dispatcher) {
        repository.contents[ZIP_ID] = GbFileContents.NotRiivolution
        val vm = details()
        vm.focus(1)
        advanceUntilIdle()

        val card = vm.state.value.deckCard as DeckCard.NotRiivolution
        assertEquals(ZIP_ID, card.file.id)
        assertEquals(DeckCardFocus.Card, vm.state.value.deckCardFocus)
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()
        assertEquals(0, repository.installs)
        assertFalse(vm.state.value.installing)
    }

    @Test
    fun `a Riivolution mod or an empty list keeps Install`() = runTest(dispatcher) {
        repository.contents[ZIP_ID] = GbFileContents.Riivolution
        val vm = details()
        vm.focus(1)
        advanceUntilIdle()
        assertEquals(ZIP_ID, (vm.state.value.deckCard as DeckCard.Ready).file.id)

        repository.contents[ZIP_ID] = GbFileContents.Unknown
        val other = details()
        other.focus(1)
        advanceUntilIdle()
        assertTrue(other.state.value.deckCard is DeckCard.Ready)
    }

    @Test
    fun `when the list can't be had Install shows and installs as today`() = runTest(dispatcher) {
        repository.failContents += ZIP_ID
        val vm = details()
        vm.focus(1)
        advanceUntilIdle()

        assertTrue(vm.state.value.deckCard is DeckCard.Ready)
        assertEquals(GbFileContents.Unknown, vm.state.value.contents[ZIP_ID])
        vm.onIntent(ModDetailsIntent.InstallDeckCard)
        advanceUntilIdle()
        assertEquals(1, repository.installs)
    }

    @Test
    fun `a slow list holds the card a moment only and a late no still counts`() = runTest(dispatcher) {
        val gate = CompletableDeferred<Unit>().also { repository.contentsGate = it }
        repository.contents[ZIP_ID] = GbFileContents.NotRiivolution
        val vm = details()
        vm.focus(1)
        advanceTimeBy(FOCUS_SETTLE_MS + 1)
        runCurrent()
        assertTrue(vm.state.value.deckCard is DeckCard.Loading)

        // The wait is over: Install shows, the list still on its way.
        advanceUntilIdle()
        assertTrue(vm.state.value.deckCard is DeckCard.Ready)

        gate.complete(Unit)
        advanceUntilIdle()
        assertTrue(vm.state.value.deckCard is DeckCard.NotRiivolution)
    }

    @Test
    fun `each file is asked once a session, a failed ask again`() = runTest(dispatcher) {
        val vm = details()
        // Every mod of the fake has the same zip.
        listOf(1L, 2L, 1L).forEach {
            vm.focus(it)
            advanceUntilIdle()
        }
        assertEquals(listOf(ZIP_ID), repository.contentsAsked)

        repository.failContents += ZIP_ID
        val failing = details()
        repository.contentsAsked.clear()
        listOf(1L, 2L).forEach {
            failing.focus(it)
            advanceUntilIdle()
        }
        assertEquals(listOf(ZIP_ID, ZIP_ID), repository.contentsAsked)
    }

    @Test
    fun `the mod's page shows it too and its Install does nothing`() = runTest(dispatcher) {
        repository.contents[ZIP_ID] = GbFileContents.NotRiivolution
        val vm = details()
        vm.onIntent(ModDetailsIntent.Open(FakeGameBananaRepository.mod(1)))
        advanceUntilIdle()

        val state = vm.state.value
        assertTrue(state.notRiivolution(ZIP_ID))
        assertFalse(state.details!!.files.any { state.installsHere(it) })
        assertTrue(state.deckCard is DeckCard.NotRiivolution)
        vm.onIntent(ModDetailsIntent.Install(ZIP_ID))
        advanceUntilIdle()
        assertEquals(0, repository.installs)
    }

    private companion object {
        const val FOCUS_SETTLE_MS = 300L
    }
}
