package jr.brian.faceship.ingame

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit

/** "Back pauses" shows at a run's start only while the pause button is hidden, and never again. */
fun showsPauseHint(pauseButtonShown: Boolean, shownBefore: Boolean): Boolean = !pauseButtonShown && !shownBefore

/**
 * Whether the "Back pauses" hint was shown, in the game process's own preferences file: the app's
 * settings file belongs to the main process, which would write its older copy back over it.
 */
class PauseHintStore internal constructor(private val prefs: Lazy<SharedPreferences>) {

    constructor(context: Context) : this(lazy { context.getSharedPreferences(PREFS, Context.MODE_PRIVATE) })

    /** True when the hint should show now; it is then recorded as shown. */
    fun take(pauseButtonShown: Boolean): Boolean {
        val store = prefs.value
        if (!showsPauseHint(pauseButtonShown, store.getBoolean(KEY_SHOWN, false))) return false
        store.edit { putBoolean(KEY_SHOWN, true) }
        return true
    }

    internal companion object {
        const val PREFS = "game_hints"
        const val KEY_SHOWN = "pause_hint_shown"
    }
}
