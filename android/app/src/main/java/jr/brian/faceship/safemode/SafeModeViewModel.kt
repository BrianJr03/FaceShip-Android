package jr.brian.faceship.safemode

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
 * Safe mode after a crash: every launch records when the game started, and a crash report (or a
 * crash of the game's process) newer than that means the last run crashed. The crash shows until
 * the player plays again, turns a mod off or dismisses it.
 */
@HiltViewModel
class SafeModeViewModel @Inject constructor(
    private val store: SafeModeStore,
    private val crashes: CrashSource,
    private val clock: Clock,
) : ViewModel() {

    private val _state = MutableStateFlow(SafeModeUiState())
    val state: StateFlow<SafeModeUiState> = _state.asStateFlow()

    private val _effects = Channel<SafeModeEffect>(Channel.BUFFERED)
    val effects: Flow<SafeModeEffect> = _effects.receiveAsFlow()

    // Store reads and writes in the order asked, so a check that started before a dismiss can't
    // show the crash again.
    private val lock = Mutex()

    fun onIntent(intent: SafeModeIntent) {
        when (intent) {
            SafeModeIntent.Check -> check()
            is SafeModeIntent.Play -> play(intent.noMods)
            SafeModeIntent.Launching -> launching()
            is SafeModeIntent.TurnOffMod -> turnOff(intent.name)
            SafeModeIntent.ViewReport -> viewReport()
            SafeModeIntent.CloseReport -> _state.update { it.copy(report = null) }
            SafeModeIntent.Dismiss -> forget()
        }
    }

    private fun check() {
        viewModelScope.launch {
            lock.withLock { checkLocked() }
        }
    }

    private suspend fun checkLocked() {
        val crash = lastCrash(
            launchedAt = store.lastLaunch(),
            reports = crashes.reports(),
            exits = crashes.exits(),
            gameProcess = crashes.gameProcess,
        )
        val lastMod = store.lastEnabledMod()
        _state.update { it.copy(crash = crash, lastEnabledMod = lastMod) }
    }

    private fun play(noMods: Boolean) {
        viewModelScope.launch { _effects.send(SafeModeEffect.StartGame(noMods)) }
    }

    /** The time is taken before the game's activity starts, so a crash in it is always newer. */
    private fun launching() {
        val now = clock.nowMillis()
        _state.update { it.copy(crash = null, report = null) }
        viewModelScope.launch {
            lock.withLock { store.setLastLaunch(now) }
        }
    }

    private fun turnOff(name: String) {
        viewModelScope.launch {
            _effects.send(SafeModeEffect.TurnOffMod(name))
            forgetLocked()
        }
    }

    private fun viewReport() {
        val name = _state.value.crash?.reportName ?: return
        viewModelScope.launch {
            val view = crashes.read(name).fold(
                onSuccess = { ReportView.Shown(it) },
                onFailure = { ReportView.Failed(name, it.userReason()) },
            )
            _state.update { it.copy(report = view) }
        }
    }

    private fun forget() {
        viewModelScope.launch { forgetLocked() }
    }

    private suspend fun forgetLocked() = lock.withLock {
        store.setLastLaunch(null)
        _state.update { it.copy(crash = null, report = null) }
    }
}
