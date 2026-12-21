package jr.brian.faceship.loadouts

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * The saved loadouts on the deck's Loadout tab. Switching hands the set to the mods list through
 * [LoadoutsEffect.Apply], so the enabled list is written by the same path as a toggle.
 */
@HiltViewModel
class LoadoutsViewModel @Inject constructor(
    private val repository: LoadoutRepository,
) : ViewModel() {

    private val _state = MutableStateFlow(LoadoutsUiState())
    val state: StateFlow<LoadoutsUiState> = _state.asStateFlow()

    private val _effects = Channel<LoadoutsEffect>(Channel.BUFFERED)
    val effects: Flow<LoadoutsEffect> = _effects.receiveAsFlow()

    init {
        viewModelScope.launch {
            repository.saved.collect { saved ->
                _state.update { state ->
                    state.copy(
                        loading = false,
                        loadouts = saved.loadouts,
                        activeId = saved.activeId,
                        editor = state.editor?.takeIf { it.stillValid(saved.loadouts) },
                    )
                }
            }
        }
    }

    fun onIntent(intent: LoadoutsIntent) {
        when (intent) {
            LoadoutsIntent.ToggleList -> _state.update { it.copy(expanded = !it.expanded, editor = null) }
            LoadoutsIntent.StartNew -> edit(LoadoutEditor.New)
            is LoadoutsIntent.StartRename -> find(intent.id)?.let { edit(LoadoutEditor.Rename(it.id, it.name)) }
            is LoadoutsIntent.StartDelete -> find(intent.id)?.let { edit(LoadoutEditor.ConfirmDelete(it.id, it.name)) }
            LoadoutsIntent.CancelEdit -> _state.update { it.copy(editor = null) }
            is LoadoutsIntent.Create -> write { repository.create(intent.name, intent.mods) }
            is LoadoutsIntent.Rename -> write { repository.rename(intent.id, intent.name) }
            is LoadoutsIntent.Delete -> write { repository.delete(intent.id) }
            is LoadoutsIntent.Switch -> switch(intent.id)
            LoadoutsIntent.DismissNotice -> _state.update { it.copy(notice = null) }
        }
    }

    private fun edit(editor: LoadoutEditor) = _state.update { it.copy(editor = editor, notice = null) }

    private fun find(id: String): Loadout? = _state.value.loadouts.firstOrNull { it.id == id }

    private fun switch(id: String) {
        val loadout = find(id) ?: return
        _state.update { it.copy(activeId = id, expanded = false, editor = null, notice = null) }
        _effects.trySend(LoadoutsEffect.Apply(loadout.mods))
        viewModelScope.launch { repository.setActive(id) }
    }

    /** Runs [work]; the editor closes on success and stays open with a notice on failure. */
    private fun write(work: suspend () -> Result<*>) {
        viewModelScope.launch {
            work().fold(
                onSuccess = { _state.update { it.copy(editor = null, notice = null) } },
                onFailure = { error ->
                    val notice = (error as? LoadoutNameTakenException)?.let { LoadoutNotice.NameTaken(it.name) }
                        ?: LoadoutNotice.SaveFailed
                    _state.update { it.copy(notice = notice) }
                },
            )
        }
    }

    private fun LoadoutEditor.stillValid(loadouts: List<Loadout>): Boolean = when (this) {
        LoadoutEditor.New -> true
        is LoadoutEditor.Rename -> loadouts.any { it.id == id }
        is LoadoutEditor.ConfirmDelete -> loadouts.any { it.id == id }
    }
}
