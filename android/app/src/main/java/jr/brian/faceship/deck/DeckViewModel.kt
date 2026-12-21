package jr.brian.faceship.deck

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The selected deck tab, shared by both screens: the bottom deck shows it and the top screen's
 * showcase follows it. Kept across rotation and process death.
 */
@HiltViewModel
class DeckViewModel @Inject constructor(private val saved: SavedStateHandle) : ViewModel() {

    private val _state = MutableStateFlow(
        DeckUiState(tab = saved.get<String>(KEY_TAB)?.let { name -> DeckTab.entries.firstOrNull { it.name == name } } ?: DeckTab.Loadout),
    )
    val state: StateFlow<DeckUiState> = _state.asStateFlow()

    fun onIntent(intent: DeckIntent) {
        val next = _state.value.reduce(intent)
        _state.value = next
        saved[KEY_TAB] = next.tab.name
    }

    private companion object {
        const val KEY_TAB = "deck_tab"
    }
}
