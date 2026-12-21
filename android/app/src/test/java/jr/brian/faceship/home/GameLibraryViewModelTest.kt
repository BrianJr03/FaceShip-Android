package jr.brian.faceship.home

import jr.brian.faceship.game.DropFile
import jr.brian.faceship.game.GameLibraryInstaller
import jr.brian.faceship.game.ImportProblem
import jr.brian.faceship.game.ImportProgress
import jr.brian.faceship.game.LibraryImportException
import jr.brian.faceship.game.UnusableReason
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.flow.take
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

/** Import, cancel, remove and the drop folder, against a fake installer. */
@OptIn(ExperimentalCoroutinesApi::class)
class GameLibraryViewModelTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private class FakeInstaller : GameLibraryInstaller {
        override val dropPath = "import/libmain.so"
        var playerCopy = false
        var drop: DropFile? = null
        var result: Result<Unit> = Result.success(Unit)
        var gate: CompletableDeferred<Unit>? = null
        val imported = mutableListOf<String>()
        var removed = 0

        override suspend fun hasPlayerCopy(): Boolean = playerCopy

        override suspend fun findDrop(): DropFile? = drop

        override suspend fun importDocument(uri: String, onProgress: (ImportProgress) -> Unit): Result<Unit> =
            run(uri, onProgress)

        override suspend fun importDrop(onProgress: (ImportProgress) -> Unit): Result<Unit> = run(DROP, onProgress)

        private suspend fun run(what: String, onProgress: (ImportProgress) -> Unit): Result<Unit> {
            imported += what
            onProgress(ImportProgress(HALF, TOTAL))
            gate?.await()
            if (result.isSuccess) playerCopy = true
            return result
        }

        override suspend fun remove(): Result<Unit> {
            removed++
            playerCopy = false
            return Result.success(Unit)
        }
    }

    private val installer = FakeInstaller()

    private fun TestScope.viewModel(): GameLibraryViewModel = GameLibraryViewModel(installer).also { advanceUntilIdle() }

    @Test
    fun `Import opens the picker`() = runTest {
        val vm = viewModel()
        val effect = async { vm.effects.first() }

        vm.onIntent(GameLibraryIntent.Pick)

        assertEquals(GameLibraryEffect.OpenPicker, effect.await())
    }

    @Test
    fun `a picked library imports with progress, then the home screen refreshes`() = runTest {
        val gate = CompletableDeferred<Unit>().also { installer.gate = it }
        val vm = viewModel()
        val effect = async { vm.effects.first() }

        vm.onIntent(GameLibraryIntent.Picked(URI))
        advanceUntilIdle()
        assertEquals(ImportProgress(HALF, TOTAL), vm.state.value.progress)

        gate.complete(Unit)
        advanceUntilIdle()

        assertEquals(listOf(URI), installer.imported)
        assertNull(vm.state.value.progress)
        assertEquals(LibraryOutcome.Imported, vm.state.value.outcome)
        assertTrue(vm.state.value.playerCopy)
        assertEquals(GameLibraryEffect.Changed, effect.await())
    }

    @Test
    fun `a failed import says why and changes nothing`() = runTest {
        installer.result = Result.failure(LibraryImportException(ImportProblem.Unusable(UnusableReason.NoSdlMain)))
        val vm = viewModel()

        vm.onIntent(GameLibraryIntent.Picked(URI))
        advanceUntilIdle()

        assertEquals(
            LibraryOutcome.ImportFailed(ImportProblem.Unusable(UnusableReason.NoSdlMain)),
            vm.state.value.outcome,
        )
        assertFalse(vm.state.value.playerCopy)
    }

    @Test
    fun `Cancel stops the copy`() = runTest {
        installer.gate = CompletableDeferred()
        val vm = viewModel()
        vm.onIntent(GameLibraryIntent.Picked(URI))
        advanceUntilIdle()
        assertTrue(vm.state.value.importing)

        vm.onIntent(GameLibraryIntent.Cancel)
        advanceUntilIdle()

        assertFalse(vm.state.value.importing)
        assertEquals(LibraryOutcome.Canceled, vm.state.value.outcome)
        assertFalse(vm.state.value.playerCopy)
    }

    @Test
    fun `a second pick while copying is ignored`() = runTest {
        installer.gate = CompletableDeferred()
        val vm = viewModel()
        vm.onIntent(GameLibraryIntent.Picked(URI))
        advanceUntilIdle()

        vm.onIntent(GameLibraryIntent.Picked("content://other"))
        advanceUntilIdle()

        assertEquals(listOf(URI), installer.imported)
    }

    @Test
    fun `a dropped library is brought in once`() = runTest {
        installer.drop = DropFile(sizeBytes = TOTAL, modifiedMillis = 1)
        val vm = viewModel()

        vm.onIntent(GameLibraryIntent.Check)
        advanceUntilIdle()
        vm.onIntent(GameLibraryIntent.Check)
        advanceUntilIdle()

        assertEquals(listOf(DROP), installer.imported)
        assertEquals(LibraryOutcome.Imported, vm.state.value.outcome)
    }

    @Test
    fun `a failed drop is not retried until a new copy lands`() = runTest {
        installer.result = Result.failure(LibraryImportException(ImportProblem.Unusable(UnusableReason.NotElf)))
        installer.drop = DropFile(sizeBytes = TOTAL, modifiedMillis = 1)
        val vm = viewModel()

        vm.onIntent(GameLibraryIntent.Check)
        advanceUntilIdle()
        vm.onIntent(GameLibraryIntent.Check)
        advanceUntilIdle()
        assertEquals(1, installer.imported.size)

        installer.drop = DropFile(sizeBytes = TOTAL, modifiedMillis = 2)
        vm.onIntent(GameLibraryIntent.Check)
        advanceUntilIdle()

        assertEquals(2, installer.imported.size)
    }

    @Test
    fun `Remove asks first, then removes on the second press`() = runTest {
        installer.playerCopy = true
        val vm = viewModel()
        vm.onIntent(GameLibraryIntent.Check)
        advanceUntilIdle()
        val effects = async { vm.effects.take(1).toList() }

        vm.onIntent(GameLibraryIntent.Remove)
        advanceUntilIdle()
        assertTrue(vm.state.value.confirmRemove)
        assertEquals(0, installer.removed)

        vm.onIntent(GameLibraryIntent.Remove)
        advanceUntilIdle()

        assertEquals(1, installer.removed)
        assertFalse(vm.state.value.confirmRemove)
        assertFalse(vm.state.value.playerCopy)
        assertEquals(LibraryOutcome.Removed, vm.state.value.outcome)
        assertEquals(listOf(GameLibraryEffect.Changed), effects.await())
    }

    @Test
    fun `another press in between takes the Remove confirmation back`() = runTest {
        installer.playerCopy = true
        val vm = viewModel()
        vm.onIntent(GameLibraryIntent.Check)
        advanceUntilIdle()

        vm.onIntent(GameLibraryIntent.Remove)
        vm.onIntent(GameLibraryIntent.Pick)
        vm.onIntent(GameLibraryIntent.Remove)
        advanceUntilIdle()

        assertEquals(0, installer.removed)
        assertTrue(vm.state.value.confirmRemove)
    }

    @Test
    fun `Remove does nothing without a player copy`() = runTest {
        val vm = viewModel()

        vm.onIntent(GameLibraryIntent.Remove)
        vm.onIntent(GameLibraryIntent.Remove)
        advanceUntilIdle()

        assertEquals(0, installer.removed)
        assertFalse(vm.state.value.confirmRemove)
    }

    private companion object {
        const val URI = "content://picked/libmain.so"
        const val DROP = "drop"
        const val TOTAL = 70L * 1024 * 1024
        const val HALF = TOTAL / 2
    }
}
