package jr.brian.faceship.home

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.game.BundleDrop
import jr.brian.faceship.game.BundleImportException
import jr.brian.faceship.game.BundleImported
import jr.brian.faceship.game.BundlePhase
import jr.brian.faceship.game.BundleProblem
import jr.brian.faceship.game.BundleProgress
import jr.brian.faceship.game.BundleRecovery
import jr.brian.faceship.game.GameBundleInstaller
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** How the last bundle import ended, shown under Import game bundle until the next one. */
sealed interface BundleOutcome {
    data class Imported(val imported: BundleImported) : BundleOutcome

    data object Canceled : BundleOutcome

    data class Failed(val problem: BundleProblem) : BundleOutcome

    /** A bundle in the drop folder was still growing (adb push not done). */
    data object StillCopying : BundleOutcome

    /** The app closed while moving an import into place; it was finished at start. */
    data object Resumed : BundleOutcome

    /** The app closed while unpacking; what it left was removed at start. */
    data object CleanedUp : BundleOutcome
}

@Immutable
data class GameBundleUiState(
    /** Non-null while an import (or the start-up recovery) runs; Import gives way to Cancel. */
    val progress: BundleProgress? = null,
    /** Cancel was pressed and the partly unpacked files are being removed. */
    val canceling: Boolean = false,
    val outcome: BundleOutcome? = null,
    /** Where adb can drop a bundle instead of picking it. */
    val dropFolder: String = "",
) {
    val busy: Boolean get() = progress != null

    /** Only checking and unpacking can stop; moving files into place and cleaning up run to the end. */
    val cancelable: Boolean
        get() = progress?.phase == BundlePhase.Checking || progress?.phase == BundlePhase.Unpacking
}

sealed interface GameBundleIntent {
    /** Resume or Check again: looks for a bundle in the drop folder and brings it in. */
    data object Check : GameBundleIntent

    data object Pick : GameBundleIntent

    /** [uri] is the content URI the system file picker returned. */
    data class Picked(val uri: String) : GameBundleIntent

    data object Cancel : GameBundleIntent
}

sealed interface GameBundleEffect {
    data object OpenPicker : GameBundleEffect

    /** Files on disk changed: the home screen reads the setup again; [imported] when a bundle just landed. */
    data class Changed(val imported: BundleImported?) : GameBundleEffect
}

/** Imports a whole game bundle (picked or from the drop folder) with progress and Cancel; recovers an interrupted one at start. */
@HiltViewModel
class GameBundleViewModel @Inject constructor(
    private val installer: GameBundleInstaller,
) : ViewModel() {

    private val _state = MutableStateFlow(GameBundleUiState(dropFolder = installer.dropFolder))
    val state: StateFlow<GameBundleUiState> = _state.asStateFlow()

    private val _effects = Channel<GameBundleEffect>(Channel.BUFFERED)
    val effects: Flow<GameBundleEffect> = _effects.receiveAsFlow()

    private var job: Job? = null

    // The drop as last tried, so it isn't tried again on every resume; a new copy differs.
    private var triedDrop: BundleDrop? = null

    init {
        recover()
    }

    fun onIntent(intent: GameBundleIntent) {
        when (intent) {
            GameBundleIntent.Check -> check()
            GameBundleIntent.Pick -> if (!_state.value.busy) _effects.trySend(GameBundleEffect.OpenPicker)
            is GameBundleIntent.Picked -> start { installer.importDocument(intent.uri, it) }
            GameBundleIntent.Cancel -> cancel()
        }
    }

    private fun recover() {
        viewModelScope.launch {
            val result = installer.recover { progress -> _state.update { it.copy(progress = progress) } }
            val outcome = result.fold(
                onSuccess = { recovery ->
                    when (recovery) {
                        BundleRecovery.Nothing -> null
                        BundleRecovery.Finished -> BundleOutcome.Resumed
                        BundleRecovery.CleanedUp -> BundleOutcome.CleanedUp
                    }
                },
                onFailure = { BundleOutcome.Failed(it.problem()) },
            )
            _state.update { it.copy(progress = null, outcome = outcome ?: it.outcome) }
            if (outcome == BundleOutcome.Resumed) _effects.send(GameBundleEffect.Changed(imported = null))
        }
    }

    private fun check() {
        if (_state.value.busy) return
        viewModelScope.launch {
            val drop = installer.findDrop() ?: return@launch
            if (drop == triedDrop) return@launch
            // An adb push still running grows the file; wait for it to hold still.
            delay(DROP_SETTLE_MILLIS)
            if (installer.findDrop() != drop) {
                _state.update { it.copy(outcome = BundleOutcome.StillCopying) }
                return@launch
            }
            if (_state.value.busy) return@launch
            triedDrop = drop
            start { installer.importDrop(drop, it) }
        }
    }

    private fun cancel() {
        val state = _state.value
        if (!state.cancelable || state.canceling) return
        _state.update { it.copy(canceling = true) }
        job?.cancel()
    }

    private fun start(import: suspend (onProgress: (BundleProgress) -> Unit) -> Result<BundleImported>) {
        if (_state.value.busy) return
        _state.update { it.copy(progress = BundleProgress(BundlePhase.Checking), outcome = null) }
        job = viewModelScope.launch {
            val outcome = try {
                import { progress -> _state.update { it.copy(progress = progress) } }.fold(
                    onSuccess = { BundleOutcome.Imported(it) },
                    onFailure = { BundleOutcome.Failed(it.problem()) },
                )
            } catch (e: CancellationException) {
                BundleOutcome.Canceled
            }
            finish(outcome)
        }
    }

    /** Runs in viewModelScope even after a cancel, so the canceled state still lands. */
    private fun finish(outcome: BundleOutcome) {
        viewModelScope.launch {
            _state.update { it.copy(progress = null, canceling = false, outcome = outcome) }
            if (outcome is BundleOutcome.Imported) _effects.send(GameBundleEffect.Changed(outcome.imported))
        }
    }

    private fun Throwable.problem(): BundleProblem = (this as? BundleImportException)?.problem ?: BundleProblem.CantSave

    companion object {
        const val DROP_SETTLE_MILLIS = 2_000L
    }
}
