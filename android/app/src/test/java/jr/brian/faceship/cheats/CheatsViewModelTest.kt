package jr.brian.faceship.cheats

import kotlinx.coroutines.Dispatchers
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

class CheatsViewModelTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private class FakeRepository(var gameId: String?, var codes: List<CheatCode> = emptyList()) : CheatRepository {
        var nextImport: Result<CheatImport> = Result.success(CheatImport(emptyList(), 0, null))
        var removedAll = false
        var library = CheatsLibrary.Ready
        var loads = 0

        override suspend fun installedGameId() = Result.success(gameId).also { loads++ }

        override suspend fun library() = library

        override suspend fun codes(gameId: String) = Result.success(codes)

        override suspend fun import(gameId: String, uri: String) = nextImport.onSuccess { codes = it.codes }

        override suspend fun setEnabled(gameId: String, name: String, enabled: Boolean): Result<List<CheatCode>> {
            codes = codes.map { if (it.name == name) it.copy(enabled = enabled) else it }
            return Result.success(codes)
        }

        override suspend fun remove(gameId: String, name: String): Result<List<CheatCode>> {
            codes = codes.filterNot { it.name == name }
            return Result.success(codes)
        }

        override suspend fun removeAll(gameId: String): Result<Unit> {
            removedAll = true
            codes = emptyList()
            return Result.success(Unit)
        }
    }

    private fun TestScope.loaded(repository: FakeRepository): CheatsViewModel =
        CheatsViewModel(repository).also {
            it.onIntent(CheatsIntent.Refresh)
            advanceUntilIdle()
        }

    @Test
    fun `no game installed turns import off`() = runTest(dispatcher) {
        val vm = loaded(FakeRepository(gameId = null))
        assertFalse(vm.state.value.loading)
        assertNull(vm.state.value.gameId)
        assertFalse(vm.state.value.canImport)
    }

    @Test
    fun `a file for another game imports with a warning`() = runTest(dispatcher) {
        val repository = FakeRepository(GAME)
        repository.nextImport = Result.success(CheatImport(listOf(code("A")), added = 1, fileGameId = "SB4P01"))
        val vm = loaded(repository)
        vm.onIntent(CheatsIntent.Import("content://a"))
        advanceUntilIdle()
        assertEquals(CheatsMessage.Imported(1, otherGameId = "SB4P01"), vm.state.value.message)

        repository.nextImport = Result.success(CheatImport(listOf(code("A")), added = 1, fileGameId = GAME))
        vm.onIntent(CheatsIntent.Import("content://b"))
        advanceUntilIdle()
        assertEquals(CheatsMessage.Imported(1, otherGameId = null), vm.state.value.message)
    }

    @Test
    fun `unsupported codes don't toggle`() = runTest(dispatcher) {
        val repository = FakeRepository(GAME, listOf(code("A"), code("B", unsupported = CheatUnsupported.Fill)))
        val vm = loaded(repository)
        vm.onIntent(CheatsIntent.Toggle("A"))
        vm.onIntent(CheatsIntent.Toggle("B"))
        advanceUntilIdle()
        assertEquals(listOf(true, false), vm.state.value.codes.map { it.enabled })
        assertEquals(listOf(true, false), repository.codes.map { it.enabled })
    }

    @Test
    fun `remove and remove all take a second press`() = runTest(dispatcher) {
        val repository = FakeRepository(GAME, listOf(code("A"), code("B")))
        val vm = loaded(repository)
        vm.onIntent(CheatsIntent.Remove("A"))
        assertEquals("A", vm.state.value.confirmRemove)
        assertEquals(2, vm.state.value.codes.size)
        vm.onIntent(CheatsIntent.Remove("A"))
        advanceUntilIdle()
        assertEquals(listOf("B"), repository.codes.map { it.name })

        vm.onIntent(CheatsIntent.RemoveAll)
        assertTrue(vm.state.value.confirmRemoveAll)
        assertFalse(repository.removedAll)
        vm.onIntent(CheatsIntent.RemoveAll)
        advanceUntilIdle()
        assertTrue(repository.removedAll)
        assertTrue(vm.state.value.codes.isEmpty())
    }

    @Test
    fun `a library built before cheats shows the note and keeps import and toggles`() = runTest(dispatcher) {
        val repository = FakeRepository(GAME, listOf(code("A")))
        repository.library = CheatsLibrary.Outdated
        val vm = loaded(repository)
        assertTrue(vm.state.value.libraryOutdated)
        assertTrue(vm.state.value.canImport)
        vm.onIntent(CheatsIntent.Toggle("A"))
        advanceUntilIdle()
        assertTrue(repository.codes.single().enabled)

        repository.library = CheatsLibrary.Ready
        vm.onIntent(CheatsIntent.Refresh)
        advanceUntilIdle()
        assertFalse(vm.state.value.libraryOutdated)
    }

    @Test
    fun `no game means no library note`() = runTest(dispatcher) {
        val repository = FakeRepository(gameId = null)
        repository.library = CheatsLibrary.Outdated
        assertFalse(loaded(repository).state.value.libraryOutdated)
    }

    @Test
    fun `a game change reads again only once the tab has loaded`() = runTest(dispatcher) {
        val repository = FakeRepository(gameId = null)
        val vm = CheatsViewModel(repository)
        vm.onIntent(CheatsIntent.GameChanged)
        advanceUntilIdle()
        assertEquals(0, repository.loads)
        assertTrue(vm.state.value.loading)

        vm.onIntent(CheatsIntent.Refresh)
        advanceUntilIdle()
        assertNull(vm.state.value.gameId)
        repository.gameId = GAME
        vm.onIntent(CheatsIntent.GameChanged)
        advanceUntilIdle()
        assertEquals(GAME, vm.state.value.gameId)
        assertEquals(2, repository.loads)
    }

    private fun code(name: String, unsupported: CheatUnsupported? = null) =
        CheatCode(name = name, lines = listOf("04001000 00000001"), unsupported = unsupported)

    private companion object {
        const val GAME = "SB4E01"
    }
}
