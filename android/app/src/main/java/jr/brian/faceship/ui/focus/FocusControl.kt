package jr.brian.faceship.ui.focus

import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.focus.onFocusChanged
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
 * [interactionSource] so it draws its focused state. While focused it is also the target of the
 * activity's [ActivationFallback], for a press that never reaches Compose. It scrolls itself
 * into view with room around it ([bringIntoViewOnFocus]), so the first and last items of a list
 * show whole; `FocusCoverageTest` keeps every gamepad control on this path.
 */
fun Modifier.focusControl(
    onActivate: () -> Unit,
    interactionSource: MutableInteractionSource? = null,
): Modifier = composed {
    val fallback = LocalActivationFallback.current
    val token = remember { Any() }
    val activate by rememberUpdatedState(onActivate)
    DisposableEffect(fallback) {
        onDispose { fallback?.onUnfocused(token) }
    }
    bringIntoViewOnFocus().onKeyEvent { event ->
        if (event.key !in ActivateKeys) return@onKeyEvent false
        // Down activates; up is consumed too so A's system fallback (D-pad center) never fires.
        if (event.type == KeyEventType.KeyDown && event.nativeKeyEvent.repeatCount == 0) activate()
        true
    }.onFocusChanged { state ->
        if (fallback == null) return@onFocusChanged
        if (state.isFocused) fallback.onFocused(token) { activate() } else fallback.onUnfocused(token)
    }.focusable(interactionSource = interactionSource)
}
