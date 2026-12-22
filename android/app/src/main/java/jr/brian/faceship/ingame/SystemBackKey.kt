package jr.brian.faceship.ingame

import android.view.InputDevice
import android.view.KeyEvent

/**
 * Back as a key event, for Android 13: it reads `enableOnBackInvokedCallback` only from the
 * application, not the activity, so GameActivity's OnBackInvokedCallback never runs there and
 * Back arrives as KEYCODE_BACK, which SDL's views would take for the game. Android 14 and later
 * hand Back to the callback before any key dispatch, so this never sees it there.
 */
object SystemBackKey {

    enum class Action {
        /** Not Back: on to SDL as before. */
        PassOn,

        /** Part of a Back press (its down, repeats or a canceled up): kept from the game. */
        Consume,

        /** The press is over: the system's Back. */
        Back,
    }

    /**
     * Every KEYCODE_BACK is the system's Back, the AYN Thor's Back key (from its built-in pad)
     * included, as on Android 14 and later; a gamepad's Select is KEYCODE_BUTTON_SELECT and still
     * reaches the game. A mouse's back button stays SDL's, which drops it.
     */
    @JvmStatic
    fun action(keyCode: Int, action: Int, source: Int, canceled: Boolean): Action = when {
        keyCode != KeyEvent.KEYCODE_BACK -> Action.PassOn
        source and InputDevice.SOURCE_MOUSE == InputDevice.SOURCE_MOUSE -> Action.PassOn
        action == KeyEvent.ACTION_UP && !canceled -> Action.Back
        else -> Action.Consume
    }
}
