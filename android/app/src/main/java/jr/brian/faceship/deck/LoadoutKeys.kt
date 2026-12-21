package jr.brian.faceship.deck

import android.view.KeyEvent
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState

/** What a gamepad button does on the top screen's Loadout, before focus or a control sees it. */
sealed interface LoadoutKeyResult {
    /** Not a Loadout button: focus, A on a control and B to go back handle it. */
    data object Pass : LoadoutKeyResult

    /** Used up with nothing to do, such as up and down while carrying a mod. */
    data object Swallow : LoadoutKeyResult

    data class Send(val intent: ModsIntent) : LoadoutKeyResult
}

/**
 * X toggles the showcased mod and Y picks it up (only while on). While a mod is carried, left and
 * right move it (held keys repeat), A or Y drops it, B cancels, and up and down stay put so focus
 * keeps to the carried tile. Releases of X and Y are swallowed with their presses.
 */
object LoadoutKeys {

    fun resolve(keyCode: Int, down: Boolean, repeatCount: Int, state: ModsUiState): LoadoutKeyResult {
        val carrying = state.carrying != null
        if (!down) {
            return if (keyCode == KeyEvent.KEYCODE_BUTTON_X || keyCode == KeyEvent.KEYCODE_BUTTON_Y) {
                LoadoutKeyResult.Swallow
            } else {
                LoadoutKeyResult.Pass
            }
        }
        return if (carrying) whileCarrying(keyCode, repeatCount) else idle(keyCode, repeatCount, state)
    }

    private fun whileCarrying(keyCode: Int, repeatCount: Int): LoadoutKeyResult = when (keyCode) {
        KeyEvent.KEYCODE_DPAD_LEFT -> LoadoutKeyResult.Send(ModsIntent.MoveCarried(-1))
        KeyEvent.KEYCODE_DPAD_RIGHT -> LoadoutKeyResult.Send(ModsIntent.MoveCarried(1))
        KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_BUTTON_Y ->
            if (repeatCount == 0) LoadoutKeyResult.Send(ModsIntent.Drop) else LoadoutKeyResult.Swallow
        KeyEvent.KEYCODE_BUTTON_B, KeyEvent.KEYCODE_BACK ->
            if (repeatCount == 0) LoadoutKeyResult.Send(ModsIntent.CancelCarry) else LoadoutKeyResult.Swallow
        KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_BUTTON_X -> LoadoutKeyResult.Swallow
        else -> LoadoutKeyResult.Pass
    }

    private fun idle(keyCode: Int, repeatCount: Int, state: ModsUiState): LoadoutKeyResult {
        val mod = state.showcased
        return when (keyCode) {
            KeyEvent.KEYCODE_BUTTON_X -> when {
                repeatCount > 0 || mod == null -> LoadoutKeyResult.Swallow
                else -> LoadoutKeyResult.Send(ModsIntent.Toggle(mod.name))
            }
            KeyEvent.KEYCODE_BUTTON_Y -> when {
                repeatCount > 0 || mod == null || !mod.enabled -> LoadoutKeyResult.Swallow
                else -> LoadoutKeyResult.Send(ModsIntent.PickUp(mod.name))
            }
            else -> LoadoutKeyResult.Pass
        }
    }
}
