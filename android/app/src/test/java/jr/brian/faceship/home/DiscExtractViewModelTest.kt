package jr.brian.faceship.home

import jr.brian.faceship.disc.DiscExtractException
import jr.brian.faceship.disc.DiscInfo
import jr.brian.faceship.disc.DiscProblem
import jr.brian.faceship.disc.DiscRepository
import jr.brian.faceship.disc.ExtractProgress
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Picking an image, the key step, progress, Cancel and failures, against a fake repository. */
@OptIn(ExperimentalCoroutinesApi::class)
class DiscExtractViewModelTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private class FakeRepository : DiscRepository {
        var needsKey = false
        var inspectResult: Result<DiscInfo>? = null
        var keyResult: Result<ByteArray> = Result.success(KEY_BYTES)
        var extractResult: Result<Unit> = Result.success(Unit)
        var gate: CompletableDeferred<Unit>? = null
        val extracted = mutableListOf<Pair<String, ByteArray?>>()
        var cleared = 0

        override suspend fun inspect(imageUri: String, key: ByteArray?): Result<DiscInfo> =
            inspectResult ?: Result.success(DiscInfo("SB4E01", needsKey, bytes = null))

        override suspend fun readKey(keyUri: String): Result<ByteArray> = keyResult

        override suspend fun extract(imageUri: String, key: ByteArray?, onProgress: (ExtractProgress) -> Unit): Result<Unit> {
            extracted += imageUri to key
            onProgress(ExtractProgress(1, 3))
            gate?.await()
            return extractResult
        }

        override suspend fun clearLeftovers() {
            cleared++
        }
    }

    private val repository = FakeRepository()

    @Test
    fun an_image_that_needs_no_key_is_extracted_and_the_home_screen_told() = runTest(dispatcher) {
        val viewModel = DiscExtractViewModel(repository)
        advanceUntilIdle()
        assertEquals("leftovers cleared once", 1, repository.cleared)
        viewModel.onIntent(DiscExtractIntent.PickImage)
        assertEquals(DiscExtractEffect.OpenImagePicker, viewModel.effects.first())
        viewModel.onIntent(DiscExtractIntent.ImagePicked(IMAGE))
        advanceUntilIdle()
        assertEquals(DiscExtractUiState(step = DiscStep.Idle, outcome = DiscOutcome.Extracted), viewModel.state.value)
        assertEquals(IMAGE, repository.extracted.single().first)
        assertNull(repository.extracted.single().second)
        assertEquals(DiscExtractEffect.Extracted, viewModel.effects.first())
    }

    @Test
    fun an_encrypted_image_waits_for_the_key_file_and_a_wrong_key_asks_again() = runTest(dispatcher) {
        repository.needsKey = true
        val viewModel = DiscExtractViewModel(repository)
        viewModel.onIntent(DiscExtractIntent.ImagePicked(IMAGE))
        advanceUntilIdle()
        assertEquals(DiscStep.NeedsKey, viewModel.state.value.step)
        assertTrue("nothing extracted yet", repository.extracted.isEmpty())

        viewModel.onIntent(DiscExtractIntent.PickKey)
        assertEquals(DiscExtractEffect.OpenKeyPicker, viewModel.effects.first())
        repository.extractResult = Result.failure(DiscExtractException(DiscProblem.WrongKey))
        viewModel.onIntent(DiscExtractIntent.KeyPicked(KEY))
        advanceUntilIdle()
        assertEquals(
            DiscExtractUiState(step = DiscStep.NeedsKey, outcome = DiscOutcome.Failed(DiscProblem.WrongKey)),
            viewModel.state.value,
        )

        repository.extractResult = Result.success(Unit)
        viewModel.onIntent(DiscExtractIntent.KeyPicked(KEY))
        advanceUntilIdle()
        assertEquals(DiscOutcome.Extracted, viewModel.state.value.outcome)
        assertArrayEquals(KEY_BYTES, repository.extracted.last().second)
    }

    @Test
    fun cancel_in_the_key_step_goes_back_without_extracting() = runTest(dispatcher) {
        repository.needsKey = true
        val viewModel = DiscExtractViewModel(repository)
        viewModel.onIntent(DiscExtractIntent.ImagePicked(IMAGE))
        advanceUntilIdle()
        viewModel.onIntent(DiscExtractIntent.Cancel)
        assertEquals(DiscExtractUiState(step = DiscStep.Idle, outcome = DiscOutcome.Canceled), viewModel.state.value)
        // A key picked after that is ignored: there is no image any more.
        viewModel.onIntent(DiscExtractIntent.KeyPicked(KEY))
        advanceUntilIdle()
        assertTrue(repository.extracted.isEmpty())
    }

    @Test
    fun progress_shows_and_cancel_stops_the_extraction() = runTest(dispatcher) {
        repository.gate = CompletableDeferred()
        val viewModel = DiscExtractViewModel(repository)
        viewModel.onIntent(DiscExtractIntent.ImagePicked(IMAGE))
        advanceUntilIdle()
        assertEquals(DiscStep.Extracting(ExtractProgress(1, 3)), viewModel.state.value.step)
        assertTrue(viewModel.state.value.busy)
        viewModel.onIntent(DiscExtractIntent.PickImage)
        viewModel.onIntent(DiscExtractIntent.Cancel)
        advanceUntilIdle()
        assertEquals(DiscExtractUiState(step = DiscStep.Idle, outcome = DiscOutcome.Canceled), viewModel.state.value)
    }

    @Test
    fun a_failure_is_shown_in_words_and_the_action_comes_back() = runTest(dispatcher) {
        repository.inspectResult = Result.failure(DiscExtractException(DiscProblem.OtherGame))
        val viewModel = DiscExtractViewModel(repository)
        viewModel.onIntent(DiscExtractIntent.ImagePicked(IMAGE))
        advanceUntilIdle()
        assertEquals(
            DiscExtractUiState(step = DiscStep.Idle, outcome = DiscOutcome.Failed(DiscProblem.OtherGame)),
            viewModel.state.value,
        )
        repository.inspectResult = Result.failure(IllegalStateException("unexpected"))
        viewModel.onIntent(DiscExtractIntent.ImagePicked(IMAGE))
        advanceUntilIdle()
        assertEquals(DiscOutcome.Failed(DiscProblem.Failed), viewModel.state.value.outcome)
    }

    private companion object {
        const val IMAGE = "content://picked/disc.rvz"
        const val KEY = "content://picked/key.bin"
        val KEY_BYTES = ByteArray(16) { 1 }
    }
}
