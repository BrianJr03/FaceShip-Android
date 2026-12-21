package jr.brian.faceship.home

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.game.DropFile
import jr.brian.faceship.game.GameLibraryInstaller
import jr.brian.faceship.game.ImportProblem
import jr.brian.faceship.game.ImportProgress
import jr.brian.faceship.game.LibraryImportException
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

/** How the last import or remove ended, shown under the game library item until the next one. */
sealed interface LibraryOutcome {
    data object Imported : LibraryOutcome

    data object Removed : LibraryOutcome

    data object Canceled : LibraryOutcome

    data class ImportFailed(val problem: ImportProblem) : LibraryOutcome

    data object RemoveFailed : LibraryOutcome
}

@Immutable
data class GameLibraryUiState(
    /** Non-null while a copy runs; Import and Remove then give way to Cancel. */
    val progress: ImportProgress? = null,
    val outcome: LibraryOutcome? = null,
    /** The player has a copy of their own (not just one a local build bundles), so Remove shows. */
    val playerCopy: Boolean = false,
    /** Remove was pressed once; the next press removes. */
    val confirmRemove: Boolean = false,
    /** Where adb can drop libmain.so instead of picking it. */
    val dropPath: String = "",
) {
    val importing: Boolean get() = progress != null
}

sealed interface GameLibraryIntent {
    /** Resume or Check again: looks for a copy in the drop folder and brings it in. */
    data object Check : GameLibraryIntent

    data object Pick : GameLibraryIntent

    /** [uri] is the content URI the system file picker returned. */
    data class Picked(val uri: String) : GameLibraryIntent

    data object Cancel : GameLibraryIntent

    /** Pressed twice: deletes the player's copy. */
    data object Remove : GameLibraryIntent
}

sealed interface GameLibraryEffect {
    data object OpenPicker : GameLibraryEffect

    /** The library on disk changed: the home screen reads its status again. */
    data object Changed : GameLibraryEffect
}

/** Imports the player's game library (a picked file or the adb drop folder), with progress and Cancel, or removes it. */
@HiltViewModel
class GameLibraryViewModel @Inject constructor(
    private val installer: GameLibraryInstaller,
) : ViewModel() {

    private val _state = MutableStateFlow(GameLibraryUiState(dropPath = installer.dropPath))
    val state: StateFlow<GameLibraryUiState> = _state.asStateFlow()

    private val _effects = Channel<GameLibraryEffect>(Channel.BUFFERED)
    val effects: Flow<GameLibraryEffect> = _effects.receiveAsFlow()

    private var job: Job? = null

    // The drop folder's file as last tried (imported, failed or canceled), so it isn't tried
    // again on every resume; a new copy has another size or time.
    private var triedDrop: DropFile? = null

    fun onIntent(intent: GameLibraryIntent) {
        if (intent != GameLibraryIntent.Remove && intent != GameLibraryIntent.Check) {
            _state.update { it.copy(confirmRemove = false) }
        }
        when (intent) {
            GameLibraryIntent.Check -> check()
            GameLibraryIntent.Pick -> if (!_state.value.importing) _effects.trySend(GameLibraryEffect.OpenPicker)
            is GameLibraryIntent.Picked -> start { installer.importDocument(intent.uri, it) }
            GameLibraryIntent.Cancel -> job?.cancel()
            GameLibraryIntent.Remove -> remove()
        }
    }

    private fun check() {
        if (_state.value.importing) return
        viewModelScope.launch {
            val drop = installer.findDrop()
            val playerCopy = installer.hasPlayerCopy()
            _state.update { it.copy(playerCopy = playerCopy) }
            if (drop != null && drop != triedDrop && !_state.value.importing) {
                triedDrop = drop
                start { installer.importDrop(it) }
            }
        }
    }

    private fun start(import: suspend (onProgress: (ImportProgress) -> Unit) -> Result<Unit>) {
        if (_state.value.importing) return
        _state.update { it.copy(progress = ImportProgress(0, null), outcome = null) }
        job = viewModelScope.launch {
            val outcome = try {
                import { progress -> _state.update { it.copy(progress = progress) } }.fold(
                    onSuccess = { LibraryOutcome.Imported },
                    onFailure = { error ->
                        LibraryOutcome.ImportFailed((error as? LibraryImportException)?.problem ?: ImportProblem.CantSave)
                    },
                )
            } catch (e: CancellationException) {
                LibraryOutcome.Canceled
            }
            finish(outcome)
        }
    }

    private fun remove() {
        val state = _state.value
        if (state.importing || !state.playerCopy) return
        if (!state.confirmRemove) {
            _state.update { it.copy(confirmRemove = true, outcome = null) }
            return
        }
        _state.update { it.copy(confirmRemove = false) }
        viewModelScope.launch {
            val outcome = installer.remove().fold(
                onSuccess = { LibraryOutcome.Removed },
                onFailure = { LibraryOutcome.RemoveFailed },
            )
            finish(outcome)
        }
    }

    /** Runs in viewModelScope even after a cancel, so the canceled state still lands. */
    private fun finish(outcome: LibraryOutcome) {
        viewModelScope.launch {
            val playerCopy = installer.hasPlayerCopy()
            _state.update { it.copy(progress = null, outcome = outcome, playerCopy = playerCopy) }
            if (outcome == LibraryOutcome.Imported || outcome == LibraryOutcome.Removed) {
                _effects.send(GameLibraryEffect.Changed)
            }
        }
    }
}
