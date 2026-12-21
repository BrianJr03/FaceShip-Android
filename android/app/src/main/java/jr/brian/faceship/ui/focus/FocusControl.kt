package jr.brian.faceship.ui.focus

import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type

private val ActivateKeys = setOf(Key.ButtonA, Key.DirectionCenter, Key.Enter, Key.NumPadEnter)

/**
 * A gamepad control: focusable even in touch mode and fires [onActivate] on A, D-pad center or
 * Enter. Compose's clickables can't take focus while the window is in touch mode, so a focus
 * request on a fresh screen fails and the first press only leaves touch mode. Pass the control's
 * [interactionSource] so it draws its focused state.
 */
fun Modifier.focusControl(
    onActivate: () -> Unit,
    interactionSource: MutableInteractionSource? = null,
): Modifier = onKeyEvent { event ->
    if (event.key !in ActivateKeys) return@onKeyEvent false
    // Down activates; up is consumed too so A's system fallback (D-pad center) never fires.
    if (event.type == KeyEventType.KeyDown && event.nativeKeyEvent.repeatCount == 0) onActivate()
    true
}.focusable(interactionSource = interactionSource)
