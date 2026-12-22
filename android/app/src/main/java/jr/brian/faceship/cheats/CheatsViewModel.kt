package jr.brian.faceship.cheats

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.ui.userReason
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * The Cheats tab, shared by both screens: the installed game's imported codes, each on or off.
 * A toggle shows at once and is saved behind it; the repository keeps the game's codes file in step.
 */
@HiltViewModel
class CheatsViewModel @Inject constructor(private val repository: CheatRepository) : ViewModel() {

    private val _state = MutableStateFlow(CheatsUiState())
    val state: StateFlow<CheatsUiState> = _state.asStateFlow()

    private val _effects = Channel<CheatsEffect>(Channel.BUFFERED)
    val effects: Flow<CheatsEffect> = _effects.receiveAsFlow()

    // Disk work one at a time in the order asked (Mutex is fair), so a read sees every earlier save.
    private val disk = Mutex()

    fun onIntent(intent: CheatsIntent) {
        when (intent) {
            CheatsIntent.Refresh -> refresh()
            CheatsIntent.GameChanged -> if (!_state.value.loading) refresh()
            CheatsIntent.PickFile -> if (_state.value.canImport) {
                clearConfirm()
                _effects.trySend(CheatsEffect.PickFile)
            }
            is CheatsIntent.Import -> import(intent.uri)
            is CheatsIntent.Toggle -> toggle(intent.name)
            is CheatsIntent.Remove -> remove(intent.name)
            CheatsIntent.RemoveAll -> removeAll()
            CheatsIntent.DismissMessage -> _state.update { it.copy(message = null) }
        }
    }

    private fun refresh() {
        viewModelScope.launch { disk.withLock { load() } }
    }

    private suspend fun load() {
        val gameId = repository.installedGameId().getOrElse { error ->
            _state.update { it.copy(loading = false, message = CheatsMessage.LoadFailed(error.userReason())) }
            return
        }
        if (gameId == null) {
            _state.update {
                it.copy(
                    loading = false,
                    gameId = null,
                    codes = emptyList(),
                    library = CheatsLibrary.Unknown,
                    confirmRemove = null,
                    confirmRemoveAll = false,
                )
            }
            return
        }
        val library = repository.library()
        repository.codes(gameId).fold(
            onSuccess = { codes ->
                _state.update { state ->
                    state.copy(
                        loading = false,
                        gameId = gameId,
                        codes = codes,
                        library = library,
                        message = state.message.takeUnless { it is CheatsMessage.LoadFailed },
                    )
                }
            },
            onFailure = { error ->
                _state.update {
                    it.copy(loading = false, gameId = gameId, library = library, message = CheatsMessage.LoadFailed(error.userReason()))
                }
            },
        )
    }

    private fun import(uri: String) {
        val gameId = _state.value.gameId ?: return
        if (_state.value.importing) return
        _state.update { it.copy(importing = true, message = null, confirmRemove = null, confirmRemoveAll = false) }
        viewModelScope.launch {
            val result = disk.withLock { repository.import(gameId, uri) }
            _state.update { state ->
                result.fold(
                    onSuccess = { imported ->
                        state.copy(
                            importing = false,
                            codes = imported.codes,
                            message = if (imported.added == 0) {
                                CheatsMessage.ImportEmpty
                            } else {
                                CheatsMessage.Imported(imported.added, imported.fileGameId?.takeIf { it != gameId })
                            },
                        )
                    },
                    onFailure = { state.copy(importing = false, message = CheatsMessage.ImportFailed(it.userReason())) },
                )
            }
        }
    }

    private fun toggle(name: String) {
        val state = _state.value
        val gameId = state.gameId ?: return
        val code = state.codes.firstOrNull { it.name == name }?.takeIf { it.supported } ?: return
        val on = !code.enabled
        _state.update { current ->
            current.copy(
                codes = current.codes.map { if (it.name == name) it.copy(enabled = on) else it },
                confirmRemove = null,
                confirmRemoveAll = false,
            )
        }
        save { repository.setEnabled(gameId, name, on) }
    }

    private fun remove(name: String) {
        val state = _state.value
        val gameId = state.gameId ?: return
        if (state.confirmRemove != name) {
            _state.update { it.copy(confirmRemove = name, confirmRemoveAll = false) }
            return
        }
        _state.update { current -> current.copy(codes = current.codes.filterNot { it.name == name }, confirmRemove = null) }
        save { repository.remove(gameId, name) }
    }

    private fun removeAll() {
        val state = _state.value
        val gameId = state.gameId ?: return
        if (state.codes.isEmpty()) return
        if (!state.confirmRemoveAll) {
            _state.update { it.copy(confirmRemoveAll = true, confirmRemove = null) }
            return
        }
        _state.update { it.copy(codes = emptyList(), confirmRemoveAll = false) }
        save { repository.removeAll(gameId) }
    }

    /** Runs [write] behind earlier disk work; on failure shows why and reads the list back. */
    private fun save(write: suspend () -> Result<*>) {
        viewModelScope.launch {
            disk.withLock {
                write().onFailure { error ->
                    load()
                    _state.update { it.copy(message = CheatsMessage.SaveFailed(error.userReason())) }
                }
            }
        }
    }

    private fun clearConfirm() = _state.update { it.copy(confirmRemove = null, confirmRemoveAll = false) }
}
