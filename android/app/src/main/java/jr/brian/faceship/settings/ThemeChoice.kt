package jr.brian.faceship.settings

import android.content.Context
import androidx.annotation.StringRes
import jr.brian.faceship.R

/** The app's look; [key] is what the preferences store. */
enum class ThemeChoice(
    val key: String,
    @param:StringRes val labelRes: Int,
    @param:StringRes val descriptionRes: Int,
    /** Ignores the system's light mode. */
    val alwaysDark: Boolean = false,
    /** Shown but not choosable until the player's game files are in place. */
    val needsGameFiles: Boolean = false,
) {
    Observatory("observatory", R.string.settings_theme_observatory, R.string.settings_theme_observatory_description),
    Dawn("dawn", R.string.settings_theme_dawn, R.string.settings_theme_dawn_description),
    DeepSpace("deep_space", R.string.settings_theme_deep_space, R.string.settings_theme_deep_space_description),
    Oled("oled", R.string.settings_theme_oled, R.string.settings_theme_oled_description, alwaysDark = true),
    Galaxy(
        "galaxy",
        R.string.settings_theme_galaxy,
        R.string.settings_theme_galaxy_description,
        alwaysDark = true,
        needsGameFiles = true,
    ),
    ;

    companion object {
        fun fromKey(key: String?): ThemeChoice = entries.firstOrNull { it.key == key } ?: Observatory
    }
}

/**
 * The saved theme, read straight from the preferences: by HomeActivity before its first frame (so
 * a saved theme never flashes the default) and by GameActivity's screens in the `:game` process.
 */
object ThemeSetting {

    @JvmStatic
    fun theme(context: Context): ThemeChoice =
        ThemeChoice.fromKey(
            context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
                .getString(PrefsSettingsRepository.KEY_THEME, null),
        )

    /** The saved "Use game art" choice, for the `:game` process's screens. */
    @JvmStatic
    fun useGameArt(context: Context): Boolean =
        context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
            .getBoolean(PrefsSettingsRepository.KEY_USE_GAME_ART, AppSettings().useGameArt)

    /** The saved "Star Pointer on focus" choice, so the `:game` process's first frame already has it. */
    @JvmStatic
    fun starPointer(context: Context): Boolean =
        context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
            .getBoolean(PrefsSettingsRepository.KEY_STAR_POINTER, AppSettings().starPointer)
}
