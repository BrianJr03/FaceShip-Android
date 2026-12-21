package jr.brian.faceship.settings

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

@Immutable
data class SettingsUiState(
    val animateStars: Boolean = AppSettings().animateStars,
    val shipPosition: ShipPosition? = AppSettings().shipPosition,
)

sealed interface SettingsIntent {
    data class SetAnimateStars(val on: Boolean) : SettingsIntent

    /** The ship let go at [x], [y] (shares of its room); off-screen values are clamped. */
    data class MoveShip(val x: Float, val y: Float) : SettingsIntent

    data object ResetShipPosition : SettingsIntent
}

/**
 * The Settings tab, shared by both screens: the top screen's list, the deck's list and the
 * theme on each screen all follow [state].
 */
@HiltViewModel
class SettingsViewModel @Inject constructor(private val repository: SettingsRepository) : ViewModel() {

    val state: StateFlow<SettingsUiState> = repository.settings
        .map { SettingsUiState(animateStars = it.animateStars, shipPosition = it.shipPosition) }
        .stateIn(viewModelScope, SharingStarted.Eagerly, SettingsUiState())

    fun onIntent(intent: SettingsIntent) {
        when (intent) {
            // A failed save leaves the switch where it was, which is the feedback.
            is SettingsIntent.SetAnimateStars -> viewModelScope.launch { repository.setAnimateStars(intent.on) }
            is SettingsIntent.MoveShip -> ShipPosition.clamped(intent.x, intent.y)?.let { position ->
                viewModelScope.launch { repository.setShipPosition(position) }
            }
            SettingsIntent.ResetShipPosition -> viewModelScope.launch { repository.setShipPosition(null) }
        }
    }
}
