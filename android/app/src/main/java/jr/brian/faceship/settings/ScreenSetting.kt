package jr.brian.faceship.settings

import android.content.Context

/**
 * The saved screen choices ("Use the second screen", "Avoid camera cutout", "Pause button"), read
 * straight from the preferences: by HomeActivity before its first frame (so a saved Off never
 * flashes the bottom screen up) and by GameActivity in the `:game` process, which starts anew on
 * each Play.
 */
object ScreenSetting {

    @JvmStatic
    fun useSecondScreen(context: Context): Boolean =
        context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
            .getBoolean(PrefsSettingsRepository.KEY_USE_SECOND_SCREEN, AppSettings().useSecondScreen)

    /**
     * The saved "Avoid camera cutout" choice, for GameActivity as it starts and HomeActivity's
     * first frame.
     */
    @JvmStatic
    fun avoidCutout(context: Context): Boolean =
        context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
            .getBoolean(PrefsSettingsRepository.KEY_AVOID_CUTOUT, AppSettings().avoidCutout)

    /** The saved "Pause button" choice, for the game's process as it starts. */
    @JvmStatic
    fun showPauseButton(context: Context): Boolean =
        context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
            .getBoolean(PrefsSettingsRepository.KEY_SHOW_PAUSE_BUTTON, AppSettings().showPauseButton)

    /** Whether the bottom screen may be used: the setting is on and no debug extra forces one screen. */
    @JvmStatic
    fun secondScreenEnabled(useSecondScreen: Boolean, forcedSingleScreen: Boolean): Boolean =
        useSecondScreen && !forcedSingleScreen
}
