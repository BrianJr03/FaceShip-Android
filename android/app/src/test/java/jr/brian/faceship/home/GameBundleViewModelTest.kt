package jr.brian.faceship.home

import jr.brian.faceship.game.BundleDrop
import jr.brian.faceship.game.BundleImportException
import jr.brian.faceship.game.BundleImported
import jr.brian.faceship.game.BundlePhase
import jr.brian.faceship.game.BundleProblem
import jr.brian.faceship.game.BundleProgress
import jr.brian.faceship.game.BundleRecovery
import jr.brian.faceship.game.GameBundleInstaller
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Import, cancel, the drop folder and start-up recovery, against a fake installer. */
@OptIn(ExperimentalCoroutinesApi::class)
class GameBundleViewModelTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private class FakeInstaller : GameBundleInstaller {
        override val dropFolder = "import"
        var recovery: Result<BundleRecovery> = Result.success(BundleRecovery.Nothing)
        val drops = ArrayDeque<BundleDrop?>()
        var lastDrop: BundleDrop? = null
        var result: Result<BundleImported> = Result.success(IMPORTED)
        var gate: CompletableDeferred<Unit>? = null
        val imported = mutableListOf<String>()

        override suspend fun recover(onProgress: (BundleProgress) -> Unit): Result<BundleRecovery> = recovery

        override suspend fun findDrop(): BundleDrop? {
            if (drops.isNotEmpty()) lastDrop = drops.removeFirst()
            return lastDrop
        }

        override suspend fun importDocument(uri: String, onProgress: (BundleProgress) -> Unit) = run(uri, onProgress)

        override suspend fun importDrop(drop: BundleDrop, onProgress: (BundleProgress) -> Unit) = run(drop.name, onProgress)

        private suspend fun run(what: String, onProgress: (BundleProgress) -> Unit): Result<BundleImported> {
            imported += what
            onProgress(BundleProgress(BundlePhase.Unpacking, 1, 3, HALF, TOTAL))
            gate?.await()
            return result
        }
    }

    private val installer = FakeInstaller()

    private fun TestScope.viewModel(): GameBundleViewModel = GameBundleViewModel(installer).also { advanceUntilIdle() }

    @Test
    fun `Import opens the picker`() = runTest {
        val vm = viewModel()
        val effect = async { vm.effects.first() }

        vm.onIntent(GameBundleIntent.Pick)

        assertEquals(GameBundleEffect.OpenPicker, effect.await())
    }

    @Test
    fun `a picked bundle imports with progress, then the home screen hears what landed`() = runTest {
        installer.gate = CompletableDeferred()
        val vm = viewModel()
        val effect = async { vm.effects.first() }

        vm.onIntent(GameBundleIntent.Picked("content://bundle"))
        runCurrent()
        assertEquals(BundleProgress(BundlePhase.Unpacking, 1, 3, HALF, TOTAL), vm.state.value.progress)
        assertTrue(vm.state.value.cancelable)
        installer.gate?.complete(Unit)
        advanceUntilIdle()

        assertNull(vm.state.value.progress)
        assertEquals(BundleOutcome.Imported(IMPORTED), vm.state.value.outcome)
        assertEquals(GameBundleEffect.Changed(IMPORTED), effect.await())
    }

    @Test
    fun `a failure says why`() = runTest {
        installer.result = Result.failure(BundleImportException(BundleProblem.LibraryChecksum))
        val vm = viewModel()

        vm.onIntent(GameBundleIntent.Picked("content://bundle"))
        advanceUntilIdle()

        assertEquals(BundleOutcome.Failed(BundleProblem.LibraryChecksum), vm.state.value.outcome)
    }

    @Test
    fun `Cancel stops the import and says nothing changed`() = runTest {
        installer.gate = CompletableDeferred()
        val vm = viewModel()

        vm.onIntent(GameBundleIntent.Picked("content://bundle"))
        runCurrent()
        vm.onIntent(GameBundleIntent.Cancel)
        assertTrue(vm.state.value.canceling)
        advanceUntilIdle()

        assertEquals(BundleOutcome.Canceled, vm.state.value.outcome)
        assertFalse(vm.state.value.busy)
        assertFalse(vm.state.value.canceling)
    }

    @Test
    fun `a settled drop imports once, not on every resume`() = runTest {
        installer.drops += listOf(DROP, DROP)
        val vm = viewModel()

        vm.onIntent(GameBundleIntent.Check)
        advanceUntilIdle()
        vm.onIntent(GameBundleIntent.Check)
        advanceUntilIdle()

        assertEquals(listOf(DROP.name), installer.imported)
    }

    @Test
    fun `a drop still growing waits and says so`() = runTest {
        installer.drops += listOf(DROP, DROP.copy(sizeBytes = TOTAL))
        val vm = viewModel()

        vm.onIntent(GameBundleIntent.Check)
        advanceUntilIdle()

        assertEquals(BundleOutcome.StillCopying, vm.state.value.outcome)
        assertTrue(installer.imported.isEmpty())

        vm.onIntent(GameBundleIntent.Check)
        advanceUntilIdle()
        assertEquals(listOf(DROP.name), installer.imported)
    }

    @Test
    fun `an import finished at start says so and refreshes the home screen`() = runTest {
        installer.recovery = Result.success(BundleRecovery.Finished)
        val vm = GameBundleViewModel(installer)
        val effect = async { vm.effects.first() }
        advanceUntilIdle()

        assertEquals(BundleOutcome.Resumed, vm.state.value.outcome)
        assertEquals(GameBundleEffect.Changed(imported = null), effect.await())
    }

    @Test
    fun `a half import removed at start says to import again`() = runTest {
        installer.recovery = Result.success(BundleRecovery.CleanedUp)

        val vm = viewModel()

        assertEquals(BundleOutcome.CleanedUp, vm.state.value.outcome)
    }

    private companion object {
        const val HALF = 50L
        const val TOTAL = 100L
        val IMPORTED = BundleImported(gameId = "SB4E01", files = 3, bytes = TOTAL, hdPack = false)
        val DROP = BundleDrop(name = "faceship-game-SB4E01-c1.zip", sizeBytes = HALF, modifiedMillis = 1)
    }
}
