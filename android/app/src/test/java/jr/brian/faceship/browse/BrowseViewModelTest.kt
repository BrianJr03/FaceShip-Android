package jr.brian.faceship.browse

import androidx.lifecycle.ViewModelStore
import jr.brian.faceship.mods.GbSort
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
    private val network = FakeNetworkStatus()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun TestScope.started(): BrowseViewModel =
        BrowseViewModel(repository, network).also { advanceUntilIdle() }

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
        network.online = false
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

    @Test
    fun `coming back online retries the search once`() = runTest(dispatcher) {
        network.online = false
        val vm = started()
        vm.search("stars")
        advanceUntilIdle()
        assertEquals(1, network.changes.subscriptionCount.value)

        network.change(true)
        network.change(true)
        advanceUntilIdle()

        assertEquals(listOf("stars" to 1), repository.searches)
        assertEquals(BrowseStatus.Ready, vm.state.value.status)
        assertEquals(0, network.changes.subscriptionCount.value)

        network.change(false)
        network.change(true)
        advanceUntilIdle()
        assertEquals(1, repository.searches.size)
    }

    @Test
    fun `a callback that disagrees with the online check does not retry`() = runTest(dispatcher) {
        network.online = false
        val vm = started()

        network.changes.tryEmit(true)
        advanceUntilIdle()

        assertTrue(repository.searches.isEmpty())
        assertEquals(BrowseStatus.Failed(BrowseProblem.Offline), vm.state.value.status)
        assertEquals(1, network.changes.subscriptionCount.value)
    }

    @Test
    fun `a next page that failed offline loads when back online`() = runTest(dispatcher) {
        val vm = started()
        network.online = false
        repository.failSearchPages += 2
        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()
        assertEquals(BrowseProblem.Offline, vm.state.value.moreProblem)

        repository.failSearchPages.clear()
        network.change(true)
        advanceUntilIdle()

        assertNull(vm.state.value.moreProblem)
        assertEquals(20, vm.state.value.mods.size)
    }

    @Test
    fun `leaving stops waiting for the network`() = runTest(dispatcher) {
        network.online = false
        val vm = started()
        val store = ViewModelStore().apply { put("browse", vm) }
        assertEquals(1, network.changes.subscriptionCount.value)

        store.clear()
        advanceUntilIdle()
        network.change(true)
        advanceUntilIdle()

        assertEquals(0, network.changes.subscriptionCount.value)
        assertTrue(repository.searches.isEmpty())
    }

    @Test
    fun `clearing the search goes back to the most downloaded`() = runTest(dispatcher) {
        val vm = started()
        vm.search("stars")
        advanceUntilIdle()

        vm.onIntent(BrowseIntent.ClearSearch)
        advanceUntilIdle()

        assertEquals("" to 1, repository.searches.last())
        assertEquals("", vm.state.value.query)
        assertEquals("", vm.state.value.searchedQuery)
        assertEquals(BrowseStatus.Ready, vm.state.value.status)
        assertEquals(10, vm.state.value.mods.size)
    }

    @Test
    fun `categories load on start and show when two have mods`() = runTest(dispatcher) {
        val vm = started()

        assertEquals(repository.categories, vm.state.value.categories)
        assertTrue(vm.state.value.showCategories)
        assertNull(vm.state.value.categoryId)
        assertEquals(listOf<Long?>(null), repository.searchedCategories)
    }

    @Test
    fun `one category hides the row`() = runTest(dispatcher) {
        repository.categories = repository.categories.take(1)
        val vm = started()

        assertFalse(vm.state.value.showCategories)
    }

    @Test
    fun `picking a category filters the list and picking it again clears it`() = runTest(dispatcher) {
        val vm = started()
        vm.onIntent(BrowseIntent.PickCategory(FakeGameBananaRepository.SKINS_ID))
        advanceUntilIdle()

        assertEquals(FakeGameBananaRepository.SKINS_ID, vm.state.value.categoryId)
        assertEquals(FakeGameBananaRepository.SKINS_ID, repository.searchedCategories.last())
        assertEquals("" to 1, repository.searches.last())

        vm.onIntent(BrowseIntent.LoadMore)
        advanceUntilIdle()
        assertEquals("" to 2, repository.searches.last())
        assertEquals(FakeGameBananaRepository.SKINS_ID, repository.searchedCategories.last())

        vm.onIntent(BrowseIntent.PickCategory(FakeGameBananaRepository.SKINS_ID))
        advanceUntilIdle()
        assertNull(vm.state.value.categoryId)
        assertEquals("" to 1, repository.searches.last())
        assertNull(repository.searchedCategories.last())
    }

    @Test
    fun `a category combines with the search and the sort`() = runTest(dispatcher) {
        val vm = started()
        vm.search("stars")
        advanceUntilIdle()
        vm.onIntent(BrowseIntent.PickCategory(FakeGameBananaRepository.MAPS_ID))
        advanceUntilIdle()

        assertEquals("stars" to 1, repository.searches.last())
        assertEquals(FakeGameBananaRepository.MAPS_ID, repository.searchedCategories.last())

        vm.onIntent(BrowseIntent.PickCategory(FakeGameBananaRepository.SKINS_ID))
        advanceUntilIdle()
        assertEquals(FakeGameBananaRepository.SKINS_ID, vm.state.value.categoryId)

        vm.onIntent(BrowseIntent.ShowAll(GbSort.Newest))
        advanceUntilIdle()
        assertEquals("" to 1, repository.searches.last())
        assertEquals(GbSort.Newest, repository.sorts.last())
        assertEquals(FakeGameBananaRepository.SKINS_ID, repository.searchedCategories.last())
    }

    @Test
    fun `categories that failed to load are asked for again on retry`() = runTest(dispatcher) {
        repository.failCategories = true
        repository.failSearchPages += 1
        val vm = started()
        assertFalse(vm.state.value.showCategories)

        repository.failCategories = false
        repository.failSearchPages.clear()
        vm.onIntent(BrowseIntent.Retry)
        advanceUntilIdle()

        assertEquals(2, repository.categoriesCalls)
        assertTrue(vm.state.value.showCategories)
    }
}
