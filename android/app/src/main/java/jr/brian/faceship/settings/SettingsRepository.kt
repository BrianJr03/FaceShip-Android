package jr.brian.faceship.settings

import androidx.compose.runtime.Immutable
import kotlinx.coroutines.flow.Flow

/** The player's app settings. Defaults apply until a value is saved. */
@Immutable
data class AppSettings(val animateStars: Boolean = true)

interface SettingsRepository {
    /** The current settings, then every change. */
    val settings: Flow<AppSettings>

    suspend fun setAnimateStars(on: Boolean): Result<Unit>
}
