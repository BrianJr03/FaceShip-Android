package jr.brian.faceship.ui.focus

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.material3.ripple
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.key
import androidx.compose.ui.semantics.Role
import jr.brian.faceship.ui.theme.FsTheme

/**
 * True where the deck's controls take gamepad focus: the single screen's rail and the game's pause
 * overlay. The bottom screen's deck is touch only (the gamepad stays on the top screen).
 */
val LocalDeckGamepad = staticCompositionLocalOf { false }

/**
 * A deck control. Touch only on the bottom screen; under [LocalDeckGamepad] also a gamepad control
 * with the focus ring (around [shape]) that scrolls into view, firing [onActivate] on A. Place it
 * before the control's fill, since the ring draws outside the bounds. While not [enabled] it stays
 * focusable, so focus never drops when it turns off under the cursor, and does nothing.
 */
fun Modifier.deckControl(
    onClick: () -> Unit,
    shape: Shape,
    role: Role,
    enabled: Boolean = true,
    onClickLabel: String? = null,
    onActivate: () -> Unit = onClick,
): Modifier = composed {
    if (!LocalDeckGamepad.current) {
        return@composed focusProperties { canFocus = false }
            .clickable(
                interactionSource = null,
                indication = ripple(),
                enabled = enabled,
                onClickLabel = onClickLabel,
                role = role,
                onClick = onClick,
            )
    }
    val source = remember { MutableInteractionSource() }
    bringIntoViewOnFocus()
        .fsFocusIndication(source, shape, FsTheme.focus.scaleRow)
        .clip(shape)
        .focusControl(onActivate = { if (enabled) onActivate() }, interactionSource = source)
        // focusControl owns focus; the clickable is for touch only.
        .focusProperties { canFocus = false }
        .clickable(
            interactionSource = source,
            indication = ripple(),
            enabled = enabled,
            onClickLabel = onClickLabel,
            role = role,
            onClick = onClick,
        )
}

/** B or Back, which the system turns B into when nothing takes it. */
fun KeyEvent.isBackKey(): Boolean = key == Key.ButtonB || key == Key.Back
