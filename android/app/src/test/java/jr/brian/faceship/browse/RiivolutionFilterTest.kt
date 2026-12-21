package jr.brian.faceship.browse

import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.fileOf
import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.mod
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.settings.FakeSharedPreferences
import jr.brian.faceship.settings.PrefsSettingsRepository
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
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

@OptIn(ExperimentalCoroutinesApi::class)
class RiivolutionFilterTest {

    private val dispatcher = StandardTestDispatcher()
    private val repository = FakeGameBananaRepository().apply { filePerMod = true }
    private val prefs = FakeSharedPreferences()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.started(): BrowseViewModel =
        browseViewModel(repository, FakeNetworkStatus(), prefs).also { advanceUntilIdle() }

    private fun TestScope.filtered(): BrowseViewModel = started().also {
        it.onIntent(BrowseIntent.ToggleRiivolutionOnly)
        advanceUntilIdle()
    }

    private fun says(contents: GbFileContents, ids: Iterable<Long>) = ids.forEach { repository.contents[fileOf(it)] = contents }

    private val BrowseViewModel.shownIds: List<Long> get() = state.value.shownMods.map { it.id }

    @Test
    fun `off asks GameBanana nothing more`() = runTest(dispatcher) {
        val vm = started()

        assertFalse(vm.state.value.riivolutionOnly)
        assertTrue(repository.detailsAsked.isEmpty())
        assertTrue(repository.contentsAsked.isEmpty())
        assertEquals(vm.state.value.mods, vm.state.value.shownMods)
    }

    @Test
    fun `on hides mods that are no Riivolution mod and tags the unknown ones`() = runTest(dispatcher) {
        says(GbFileContents.Riivolution, 0L..4L)
        says(GbFileContents.NotRiivolution, 5L..6L)
        val vm = filtered()

        // 8 show from page 1, fewer than enough, so page 2 loads by itself and is checked too.
        assertEquals(listOf(1, 2), repository.searches.map { it.second })
        assertEquals((0L..4L) + (7L..19L), vm.shownIds)
        assertFalse(vm.state.value.notChecked(0))
        assertTrue(vm.state.value.notChecked(7))
        assertTrue(prefs.getBoolean(PrefsSettingsRepository.KEY_DISCOVER_RIIVOLUTION_ONLY, false))
    }

    @Test
    fun `pages load until enough cards show or the list ends`() = runTest(dispatcher) {
        says(GbFileContents.NotRiivolution, 0L until 25L)
        repository.contents[fileOf(3)] = GbFileContents.Riivolution
        val vm = filtered()

        assertEquals(listOf(1, 2, 3), repository.searches.map { it.second })
        assertEquals(listOf(3L), vm.shownIds)
        assertTrue(vm.state.value.complete)
        assertFalse(vm.state.value.checksPending)
        assertEquals(25, repository.detailsAsked.size)
    }

    @Test
    fun `a list with none left says so`() = runTest(dispatcher) {
        says(GbFileContents.NotRiivolution, 0L until 25L)
        val vm = filtered()

        assertTrue(vm.state.value.allHidden)
        assertTrue(vm.state.value.complete)
    }

    @Test
    fun `enough cards stop the paging`() = runTest(dispatcher) {
        val big = FakeGameBananaRepository(total = 60, pageSize = 15).apply { filePerMod = true }
        val vm = browseViewModel(big, FakeNetworkStatus(), prefs).also { advanceUntilIdle() }
        vm.onIntent(BrowseIntent.ToggleRiivolutionOnly)
        advanceUntilIdle()

        assertEquals(listOf(1), big.searches.map { it.second })
        assertEquals(15, big.detailsAsked.size)
    }

    @Test
    fun `a next page waits for the checks of the mods listed`() = runTest(dispatcher) {
        val big = FakeGameBananaRepository(total = 60, pageSize = 15).apply { filePerMod = true }
        val gate = CompletableDeferred<Unit>().also { big.contentsGate = it }
        val vm = browseViewModel(big, FakeNetworkStatus(), prefs).also { advanceUntilIdle() }
        vm.onIntent(BrowseIntent.ToggleRiivolutionOnly)
        advanceUntilIdle()
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()

        assertEquals(listOf(1), big.searches.map { it.second })
        assertTrue(vm.state.value.checksPending)

        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf(1, 2), big.searches.map { it.second })
        assertFalse(vm.state.value.checksPending)
    }

    @Test
    fun `turning it off stops the checks and shows every mod`() = runTest(dispatcher) {
        val gate = CompletableDeferred<Unit>().also { repository.contentsGate = it }
        says(GbFileContents.NotRiivolution, 0L until 25L)
        val vm = filtered()
        val asked = repository.detailsAsked.size

        vm.onIntent(BrowseIntent.ToggleRiivolutionOnly)
        gate.complete(Unit)
        advanceUntilIdle()

        assertEquals(asked, repository.detailsAsked.size)
        assertEquals(vm.state.value.mods, vm.state.value.shownMods)
        assertFalse(prefs.getBoolean(PrefsSettingsRepository.KEY_DISCOVER_RIIVOLUTION_ONLY, true))
    }

    @Test
    fun `the saved choice applies at start and a new list starts its checks over`() = runTest(dispatcher) {
        prefs.edit().putBoolean(PrefsSettingsRepository.KEY_DISCOVER_RIIVOLUTION_ONLY, true).commit()
        says(GbFileContents.Riivolution, 0L until 25L)
        val vm = started()

        assertTrue(vm.state.value.riivolutionOnly)
        assertEquals(20, repository.detailsAsked.size)

        vm.onIntent(BrowseIntent.QueryChanged("stars"))
        vm.onIntent(BrowseIntent.Search)
        advanceUntilIdle()
        // The same mods again: answered from the session's answers, not asked again.
        assertEquals(20, repository.detailsAsked.size)
        assertEquals((0L until 20L).toList(), vm.shownIds)
    }

    @Test
    fun `a failed check counts as unknown for this list only`() = runTest(dispatcher) {
        says(GbFileContents.Riivolution, 0L until 25L)
        repository.failContents += fileOf(0)
        val vm = filtered()

        assertEquals(GbFileContents.Unknown, vm.state.value.riivolution[0L])
        assertTrue(vm.state.value.notChecked(0))
    }

    @Test
    fun `the focused card stays while hidden so focus can move off it`() {
        val state = BrowseUiState(
            mods = (1L..4L).map { mod(it) },
            status = BrowseStatus.Ready,
            riivolutionOnly = true,
            riivolution = mapOf(2L to GbFileContents.NotRiivolution, 3L to GbFileContents.NotRiivolution),
        )

        assertEquals(listOf(1L, 4L), cardsOf(state, focusedId = null).map { it.id })
        assertEquals(listOf(1L, 4L), cardsOf(state, focusedId = 1).map { it.id })
        assertEquals(listOf(1L, 2L, 4L), cardsOf(state, focusedId = 2).map { it.id })
        assertEquals(listOf(1L, 4L), cardsOf(state, focusedId = 99).map { it.id })
    }

    @Test
    fun `the count follows the filter`() {
        val state = BrowseUiState(
            mods = (1L..3L).map { mod(it) },
            total = 40,
            status = BrowseStatus.Ready,
            riivolution = mapOf(1L to GbFileContents.NotRiivolution, 2L to GbFileContents.Riivolution),
        )

        assertEquals(40, state.resultCount)
        assertEquals(2, state.copy(riivolutionOnly = true).resultCount)
        assertEquals(0, state.copy(riivolutionOnly = true, mods = listOf(mod(1))).resultCount)
    }

    @Test
    fun `focus moves to the next card that stays, else the one before`() {
        val cards = listOf(1L, 2L, 3L, 4L)

        assertEquals(4L, neighborOf(cards, leaving = 2, staying = setOf(1L, 4L)))
        assertEquals(1L, neighborOf(cards, leaving = 4, staying = setOf(1L)))
        assertNull(neighborOf(cards, leaving = 2, staying = emptySet()))
        assertNull(neighborOf(cards, leaving = 9, staying = setOf(1L)))
    }
}
