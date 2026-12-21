package jr.brian.faceship.settings

import android.content.Context

/**
 * The saved driver choice for GameActivity in the `:game` process. Each Play starts that process
 * anew, so it reads what the home screen last committed.
 */
object GameDriverSetting {

    @JvmStatic
    fun useSystemDriver(context: Context): Boolean {
        val prefs = context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
        return DriverChoice.fromKey(prefs.getString(PrefsSettingsRepository.KEY_DRIVER, null)) == DriverChoice.System
    }
}
