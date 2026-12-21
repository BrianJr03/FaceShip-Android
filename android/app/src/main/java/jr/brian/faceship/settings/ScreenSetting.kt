package jr.brian.faceship.settings

import android.content.Context

/**
 * The saved "Use the second screen" choice, read straight from the preferences: by HomeActivity
 * before its first frame (so a saved Off never flashes the bottom screen up) and by GameActivity
 * in the `:game` process, which starts anew on each Play.
 */
object ScreenSetting {

    @JvmStatic
    fun useSecondScreen(context: Context): Boolean =
        context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
            .getBoolean(PrefsSettingsRepository.KEY_USE_SECOND_SCREEN, AppSettings().useSecondScreen)

    /** Whether the bottom screen may be used: the setting is on and no debug extra forces one screen. */
    @JvmStatic
    fun secondScreenEnabled(useSecondScreen: Boolean, forcedSingleScreen: Boolean): Boolean =
        useSecondScreen && !forcedSingleScreen
}
