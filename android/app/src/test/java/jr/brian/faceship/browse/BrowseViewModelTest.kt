package jr.brian.faceship.browse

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
class BrowseViewModelTest {

    private val dispatcher = StandardTestDispatcher()
    private val repository = FakeGameBananaRepository()
    private var online = true

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.started(): BrowseViewModel =
        BrowseViewModel(repository) { online }.also { advanceUntilIdle() }

    private fun BrowseViewModel.search(query: String) {
        onIntent(BrowseIntent.QueryChanged(query))
        onIntent(BrowseIntent.Search)
    }

    @Test
    fun `opens on the most downloaded`() = runTest(dispatcher) {
        val vm = started()

        assertEquals(listOf("" to 1), repository.searches)
        assertEquals(BrowseStatus.Ready, vm.state.value.status)
        assertEquals(10, vm.state.value.mods.size)
        assertFalse(vm.state.value.complete)
    }

    @Test
    fun `searches the trimmed query`() = runTest(dispatcher) {
        val vm = started()
        vm.search("  stars ")
        advanceUntilIdle()

        assertEquals("stars" to 1, repository.searches.last())
        assertEquals("stars", vm.state.value.searchedQuery)
    }

    @Test
    fun `a query under three letters is not sent`() = runTest(dispatcher) {
        val vm = started()
        vm.search("ab")
        advanceUntilIdle()

        assertEquals(1, repository.searches.size)
        assertEquals(BrowseStatus.TooShort, vm.state.value.status)
        assertTrue(vm.state.value.mods.isEmpty())
    }

    @Test
    fun `no results is empty`() = runTest(dispatcher) {
        val vm = started()
        repository.total = 0
        vm.search("nothing")
        advanceUntilIdle()

        assertEquals(BrowseStatus.Empty, vm.state.value.status)
        assertTrue(vm.state.value.complete)
    }

    @Test
    fun `loads pages until the last`() = runTest(dispatcher) {
        val vm = started()
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()

        assertEquals(listOf(1, 2, 3), repository.searches.map { it.second })
        assertEquals(25, vm.state.value.mods.size)
        assertTrue(vm.state.value.complete)
        assertEquals((0L until 25L).toList(), vm.state.value.mods.map { it.id })
    }

    @Test
    fun `load more while a page loads asks once`() = runTest(dispatcher) {
        val vm = started()
        vm.onIntent(BrowseIntent.LoadMore)
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()

        assertEquals(listOf(1, 2), repository.searches.map { it.second })
    }

    @Test
    fun `a failed search shows the reason and retries`() = runTest(dispatcher) {
        repository.failSearchPages += 1
        val vm = started()

        assertEquals(BrowseStatus.Failed(BrowseProblem.Error("server said no")), vm.state.value.status)

        repository.failSearchPages.clear()
        vm.onIntent(BrowseIntent.Retry)
        advanceUntilIdle()

        assertEquals(BrowseStatus.Ready, vm.state.value.status)
    }

    @Test
    fun `offline skips the call`() = runTest(dispatcher) {
        online = false
        val vm = started()

        assertTrue(repository.searches.isEmpty())
        assertEquals(BrowseStatus.Failed(BrowseProblem.Offline), vm.state.value.status)
    }

    @Test
    fun `a failed next page keeps the results and retries that page`() = runTest(dispatcher) {
        val vm = started()
        repository.failSearchPages += 2
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()

        assertEquals(BrowseStatus.Ready, vm.state.value.status)
        assertEquals(10, vm.state.value.mods.size)
        assertEquals(BrowseProblem.Error("server said no"), vm.state.value.moreProblem)

        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()
        assertEquals(2, repository.searches.size)

        repository.failSearchPages.clear()
        vm.onIntent(BrowseIntent.Retry)
        advanceUntilIdle()

        assertNull(vm.state.value.moreProblem)
        assertEquals(20, vm.state.value.mods.size)
    }

    @Test
    fun `a new search replaces the results`() = runTest(dispatcher) {
        val vm = started()
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()
        vm.search("stars")
        advanceUntilIdle()

        assertEquals("stars" to 1, repository.searches.last())
        assertEquals(10, vm.state.value.mods.size)
    }
}
