package jr.brian.faceship.ui.focus

import android.view.KeyEvent
import androidx.compose.runtime.staticCompositionLocalOf

/**
 * Activates the focused [focusControl] when an activation key reaches the activity unhandled.
 * After a resume, Compose can drop a key while its focus tree is still being updated, or the key
 * can miss the ComposeView, though a control still shows focus; without this the first A did
 * nothing. Controls register while focused; the latest one still focused wins, so a dialog's
 * control closing hands back to the screen's. Main thread only.
 */
class ActivationFallback {

    private val focused = LinkedHashMap<Any, () -> Unit>()
    private val keysDown = mutableSetOf<Int>()

    fun onFocused(token: Any, onActivate: () -> Unit) {
        focused.remove(token)
        focused[token] = onActivate
    }

    fun onUnfocused(token: Any) {
        focused.remove(token)
    }

    /**
     * For a key nothing else handled: true when it was ours. A down activates once; its up (and
     * repeats) are consumed too, so A's system fallback (D-pad center) never fires.
     */
    fun onUnhandledKey(keyCode: Int, down: Boolean, repeatCount: Int): Boolean {
        if (keyCode !in ActivateKeyCodes) return false
        if (!down) return keysDown.remove(keyCode)
        if (repeatCount > 0) return keyCode in keysDown
        val activate = focused.values.lastOrNull() ?: return false
        keysDown += keyCode
        activate()
        return true
    }

    fun onUnhandledKey(event: KeyEvent): Boolean = onUnhandledKey(
        keyCode = event.keyCode,
        down = event.action == KeyEvent.ACTION_DOWN,
        repeatCount = event.repeatCount,
    )

    private companion object {
        val ActivateKeyCodes = setOf(
            KeyEvent.KEYCODE_BUTTON_A,
            KeyEvent.KEYCODE_DPAD_CENTER,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER,
        )
    }
}

/** The activity's [ActivationFallback]; none in previews. */
val LocalActivationFallback = staticCompositionLocalOf<ActivationFallback?> { null }
