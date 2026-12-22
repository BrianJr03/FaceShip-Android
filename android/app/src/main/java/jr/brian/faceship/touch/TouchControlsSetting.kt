package jr.brian.faceship.touch

import android.content.Context
import androidx.annotation.StringRes
import androidx.core.content.edit
import jr.brian.faceship.R
import jr.brian.faceship.settings.AppSettings
import jr.brian.faceship.settings.PrefsSettingsRepository
import kotlin.math.roundToInt

/** Settings' "Touch controls"; [key] is what the preferences store. */
enum class TouchControlsMode(
    val key: String,
    @param:StringRes val labelRes: Int,
    @param:StringRes val descriptionRes: Int,
) {
    /** Shown while no gamepad is in use: hidden by a gamepad's first press, back on a touch. */
    Auto("auto", R.string.settings_touch_auto, R.string.settings_touch_auto_description),

    /** Shown all game long, even after a gamepad press. */
    On("on", R.string.settings_touch_on, R.string.settings_touch_on_description),
    Off("off", R.string.settings_touch_off, R.string.settings_touch_off_description),
    ;

    companion object {
        fun fromKey(key: String?): TouchControlsMode = entries.firstOrNull { it.key == key } ?: Auto
    }
}

/** The controls' opacity at rest, as Settings' slider offers it. */
object TouchOpacity {
    const val MIN = 0.2f
    const val MAX = 1f
    const val STEP = 0.05f
    const val DEFAULT = 0.45f

    private val steps: Int get() = ((MAX - MIN) / STEP).roundToInt()

    /** [value] in range and on a step (in whole percents, so equal steps compare equal); the default when it is not a number. */
    fun clamp(value: Float): Float {
        if (value.isNaN()) return DEFAULT
        val step = ((value.coerceIn(MIN, MAX) - MIN) / STEP).roundToInt().coerceIn(0, steps)
        return ((MIN * PERCENT).roundToInt() + step * (STEP * PERCENT).roundToInt()) / PERCENT
    }

    /** One step up (positive [direction]) or down, kept in range. */
    fun step(value: Float, direction: Int): Float = clamp(clamp(value) + direction.coerceIn(-1, 1) * STEP)

    /** The share of the slider's track (0 to 1) for [value]. */
    fun fraction(value: Float): Float = (clamp(value) - MIN) / (MAX - MIN)

    /** The value at [fraction] (0 to 1) of the track. */
    fun atFraction(fraction: Float): Float = clamp(MIN + fraction.coerceIn(0f, 1f) * (MAX - MIN))

    fun percent(value: Float): Int = (clamp(value) * PERCENT).roundToInt()

    private const val PERCENT = 100f
}

/**
 * The saved touch controls choices, read straight from the preferences by GameActivity in the
 * `:game` process as the game starts; they don't change mid-run. The one-time hint is the
 * `:game` process's own, in its own file, so the main process never writes over it.
 */
object TouchControlsSetting {
    private const val HINT_PREFS = "touch_controls"
    private const val KEY_HINT_SEEN = "hint_seen"

    @JvmStatic
    fun mode(context: Context): TouchControlsMode =
        TouchControlsMode.fromKey(
            context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
                .getString(PrefsSettingsRepository.KEY_TOUCH_CONTROLS, null),
        )

    @JvmStatic
    fun opacity(context: Context): Float =
        TouchOpacity.clamp(
            context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
                .getFloat(PrefsSettingsRepository.KEY_TOUCH_OPACITY, AppSettings().touchOpacity),
        )

    fun hintSeen(context: Context): Boolean =
        context.getSharedPreferences(HINT_PREFS, Context.MODE_PRIVATE).getBoolean(KEY_HINT_SEEN, false)

    fun setHintSeen(context: Context) =
        context.getSharedPreferences(HINT_PREFS, Context.MODE_PRIVATE).edit { putBoolean(KEY_HINT_SEEN, true) }
}
