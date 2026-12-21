package jr.brian.faceship.home

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.drivers.DriverStartupCrash
import jr.brian.faceship.drivers.DriverStoreRepository
import jr.brian.faceship.drivers.DriverStoreState
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The question Play asks after a start with [driverName] crashed. */
@Immutable
data class DriverPrompt(val driverName: String, val crash: DriverStartupCrash, val noMods: Boolean)

@Immutable
data class DriverPromptUiState(val prompt: DriverPrompt? = null)

sealed interface DriverPromptIntent {
    /** Every Play goes through here; it starts the game at once unless the chosen driver crashed last time. */
    data class Play(val noMods: Boolean) : DriverPromptIntent

    /** This run uses the system's driver; the choice in Settings stays. */
    data object UseSystemOnce : DriverPromptIntent

    /** This run tries the chosen driver again. */
    data object KeepDriver : DriverPromptIntent

    /** Back: no game, nothing changes. */
    data object Dismiss : DriverPromptIntent
}

sealed interface DriverPromptEffect {
    data class StartGame(val noMods: Boolean, val systemDriverOnce: Boolean) : DriverPromptEffect
}

/** What Play does with the store as it is: ask about [DriverStoreState.crashedWith], else start. */
fun driverPromptFor(state: DriverStoreState?, noMods: Boolean): DriverPrompt? {
    val driver = state?.crashedWith ?: return null
    val crash = state.crash ?: return null
    return DriverPrompt(driverName = driver.name, crash = crash, noMods = noMods)
}

/**
 * After a start with the chosen custom driver crashed, Play asks before using it again: the
 * system's driver this time, or the same driver once more. Neither answer changes the saved
 * choice; the question comes back at each Play until a start goes well or the player chooses a
 * driver in Settings. A store that can't be read never stops Play.
 */
@HiltViewModel
class DriverPromptViewModel @Inject constructor(
    private val drivers: DriverStoreRepository,
) : ViewModel() {

    private val _state = MutableStateFlow(DriverPromptUiState())
    val state: StateFlow<DriverPromptUiState> = _state.asStateFlow()

    private val _effects = Channel<DriverPromptEffect>(Channel.BUFFERED)
    val effects: Flow<DriverPromptEffect> = _effects.receiveAsFlow()

    fun onIntent(intent: DriverPromptIntent) {
        when (intent) {
            is DriverPromptIntent.Play -> play(intent.noMods)
            DriverPromptIntent.UseSystemOnce -> answer(systemDriverOnce = true)
            DriverPromptIntent.KeepDriver -> answer(systemDriverOnce = false)
            DriverPromptIntent.Dismiss -> _state.update { it.copy(prompt = null) }
        }
    }

    private fun play(noMods: Boolean) {
        if (_state.value.prompt != null) return
        viewModelScope.launch {
            val prompt = driverPromptFor(drivers.state().getOrNull(), noMods)
            if (prompt == null) {
                _effects.send(DriverPromptEffect.StartGame(noMods, systemDriverOnce = false))
            } else {
                _state.update { it.copy(prompt = prompt) }
            }
        }
    }

    private fun answer(systemDriverOnce: Boolean) {
        val prompt = _state.value.prompt ?: return
        _state.update { it.copy(prompt = null) }
        viewModelScope.launch { _effects.send(DriverPromptEffect.StartGame(prompt.noMods, systemDriverOnce)) }
    }
}
