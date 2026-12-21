package jr.brian.faceship.home

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.disc.DiscExtractException
import jr.brian.faceship.disc.DiscProblem
import jr.brian.faceship.disc.DiscRepository
import jr.brian.faceship.disc.ExtractProgress
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Where extracting a disc image is. */
@Immutable
sealed interface DiscStep {
    data object Idle : DiscStep

    /** Reading the picked image (or checking the key) before anything is written. */
    data object Checking : DiscStep

    /** The image keeps the game encrypted: the player picks their key file, or cancels. */
    data object NeedsKey : DiscStep

    data class Extracting(val progress: ExtractProgress) : DiscStep
}

/** How the last try ended, shown under the action until the next one. */
sealed interface DiscOutcome {
    data object Extracted : DiscOutcome

    data object Canceled : DiscOutcome

    data class Failed(val problem: DiscProblem) : DiscOutcome
}

@Immutable
data class DiscExtractUiState(
    val step: DiscStep = DiscStep.Idle,
    val outcome: DiscOutcome? = null,
) {
    /** Checking or extracting: Cancel shows, and the screen stays on. */
    val busy: Boolean get() = step == DiscStep.Checking || step is DiscStep.Extracting
}

sealed interface DiscExtractIntent {
    data object PickImage : DiscExtractIntent

    /** [uri] is the content URI the system file picker returned. */
    data class ImagePicked(val uri: String) : DiscExtractIntent

    data object PickKey : DiscExtractIntent

    data class KeyPicked(val uri: String) : DiscExtractIntent

    /** Stops a check or extraction, or leaves the key step. */
    data object Cancel : DiscExtractIntent
}

sealed interface DiscExtractEffect {
    data object OpenImagePicker : DiscExtractEffect

    data object OpenKeyPicker : DiscExtractEffect

    /** The game files are in place: the home screen reads its setup again. */
    data object Extracted : DiscExtractEffect
}

/** The setup checklist's "Extract from a disc image": pick, key file when needed, progress and Cancel. */
@HiltViewModel
class DiscExtractViewModel @Inject constructor(
    private val repository: DiscRepository,
) : ViewModel() {

    private val _state = MutableStateFlow(DiscExtractUiState())
    val state: StateFlow<DiscExtractUiState> = _state.asStateFlow()

    private val _effects = Channel<DiscExtractEffect>(Channel.BUFFERED)
    val effects: Flow<DiscExtractEffect> = _effects.receiveAsFlow()

    private var job: Job? = null
    private var imageUri: String? = null

    init {
        viewModelScope.launch { repository.clearLeftovers() }
    }

    fun onIntent(intent: DiscExtractIntent) {
        when (intent) {
            DiscExtractIntent.PickImage -> if (!_state.value.busy) _effects.trySend(DiscExtractEffect.OpenImagePicker)
            is DiscExtractIntent.ImagePicked -> picked(intent.uri)
            DiscExtractIntent.PickKey -> if (_state.value.step == DiscStep.NeedsKey) _effects.trySend(DiscExtractEffect.OpenKeyPicker)
            is DiscExtractIntent.KeyPicked -> keyPicked(intent.uri)
            DiscExtractIntent.Cancel -> cancel()
        }
    }

    private fun picked(uri: String) {
        if (_state.value.busy) return
        imageUri = uri
        run(afterKeyProblem = DiscStep.Idle) {
            val info = repository.inspect(uri, null).getOrThrow()
            if (info.needsKey) {
                _state.update { it.copy(step = DiscStep.NeedsKey) }
                return@run null
            }
            extract(uri, null)
        }
    }

    private fun keyPicked(keyUri: String) {
        val uri = imageUri
        if (_state.value.step != DiscStep.NeedsKey || uri == null) return
        // A wrong or unreadable key goes back to the key step, so another can be picked.
        run(afterKeyProblem = DiscStep.NeedsKey) {
            val key = repository.readKey(keyUri).getOrThrow()
            extract(uri, key)
        }
    }

    private suspend fun extract(uri: String, key: ByteArray?): DiscOutcome {
        repository.extract(uri, key) { progress ->
            _state.update { if (it.busy) it.copy(step = DiscStep.Extracting(progress)) else it }
        }.getOrThrow()
        return DiscOutcome.Extracted
    }

    /** Runs [work] (null: it set the next step itself) and lands its outcome. */
    private fun run(afterKeyProblem: DiscStep, work: suspend () -> DiscOutcome?) {
        _state.update { it.copy(step = DiscStep.Checking, outcome = null) }
        job = viewModelScope.launch {
            val outcome = try {
                work() ?: return@launch
            } catch (e: CancellationException) {
                DiscOutcome.Canceled
            } catch (e: DiscExtractException) {
                DiscOutcome.Failed(e.problem)
            } catch (e: Exception) {
                DiscOutcome.Failed(DiscProblem.Failed)
            }
            val keyProblem = outcome is DiscOutcome.Failed &&
                (outcome.problem == DiscProblem.WrongKey || outcome.problem == DiscProblem.BadKeyFile)
            val next = if (keyProblem) afterKeyProblem else DiscStep.Idle
            _state.update { it.copy(step = next, outcome = outcome) }
            if (next == DiscStep.Idle) imageUri = null
            if (outcome == DiscOutcome.Extracted) _effects.send(DiscExtractEffect.Extracted)
        }
    }

    private fun cancel() {
        when (_state.value.step) {
            DiscStep.NeedsKey -> {
                imageUri = null
                _state.update { it.copy(step = DiscStep.Idle, outcome = DiscOutcome.Canceled) }
            }
            DiscStep.Checking, is DiscStep.Extracting -> job?.cancel()
            DiscStep.Idle -> Unit
        }
    }
}
