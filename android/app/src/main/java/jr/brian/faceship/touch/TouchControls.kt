package jr.brian.faceship.touch

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.absolutePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The stick's zone and the stick in it, placed for [layout] from the window's bottom left (its
 * view sits there). A touch in the zone brings the base under the thumb and the knob follows;
 * at rest the base waits in the zone's bottom left at [opacity]. Hidden from accessibility, as
 * the game itself is.
 */
@Composable
fun TouchStickCluster(layout: TouchLayout, input: TouchControlsInput, opacity: Float, modifier: Modifier = Modifier) {
    val zone = layout.stickZone
    TouchStick(
        layout = layout,
        input = input,
        opacity = opacity,
        modifier = modifier
            .clearAndSetSemantics {}
            .absolutePadding(left = zone.left.dp, bottom = (layout.height - zone.bottom).dp)
            .size(zone.width.dp, zone.height.dp),
    )
}

/** The buttons placed for [layout] from the window's bottom right (their view sits there). */
@Composable
fun TouchButtonsCluster(layout: TouchLayout, input: TouchControlsInput, opacity: Float, modifier: Modifier = Modifier) {
    val bounds = layout.buttonsBounds
    val haptic = LocalHapticFeedback.current
    Box(
        modifier = modifier
            .clearAndSetSemantics {}
            .absolutePadding(right = (layout.width - bounds.right).dp, bottom = (layout.height - bounds.bottom).dp)
            .size(bounds.width.dp, bounds.height.dp),
    ) {
        layout.buttons.forEach { (control, rect) ->
            TouchButton(
                control = control,
                pressed = control in input.pressed,
                opacity = opacity,
                modifier = Modifier
                    .absoluteOffset(x = (rect.left - bounds.left).dp, y = (rect.top - bounds.top).dp)
                    .size(rect.width.dp, rect.height.dp)
                    .holdToPress(control, input) { haptic.performHapticFeedback(HapticFeedbackType.VirtualKey) },
            )
        }
    }
}

/**
 * One button: glass at [opacity] with a hairline; pressed, the raised glass with an accent ring,
 * a little smaller and nearly opaque. A, the focal one, is the biggest and has its letter in the
 * accent.
 */
@Composable
fun TouchButton(control: TouchControl, pressed: Boolean, opacity: Float, modifier: Modifier = Modifier) {
    val tokens = FsTheme.touchControls
    val colors = FsTheme.colors
    val shape = if (control.shape == TouchShape.Pill) FsTheme.shapes.pill else CircleShape
    val scale by animateFloatAsState(
        targetValue = if (pressed) tokens.pressedScale else 1f,
        animationSpec = FsTheme.motion.state(),
        label = "touchPress",
    )
    val style = if (control == TouchControl.Spin) FsTheme.typography.label else FsTheme.typography.title
    Box(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
                alpha = if (pressed) lerp(opacity, 1f, tokens.pressedLift) else opacity
            }
            .clip(shape)
            .background(if (pressed) colors.glassHigh else colors.glass)
            .border(
                width = if (pressed) tokens.ringWidth else FsTheme.focus.borderWidth,
                color = if (pressed) colors.accent else colors.glassBorder,
                shape = shape,
            )
            .padding(FsTheme.spacing.xs),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(
            text = stringResource(control.labelRes),
            style = style.copy(color = if (control.shape == TouchShape.Primary) colors.accent else colors.textPrimary),
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(maxFontSize = style.fontSize),
        )
    }
}

/** A finger's place on the stick, in dp from the zone's top left. */
private data class StickTouch(val centerX: Float, val centerY: Float, val knobX: Float, val knobY: Float)

@Composable
private fun TouchStick(layout: TouchLayout, input: TouchControlsInput, opacity: Float, modifier: Modifier = Modifier) {
    val haptic = LocalHapticFeedback.current
    val current by rememberUpdatedState(layout)
    var touch by remember { mutableStateOf<StickTouch?>(null) }
    val base = layout.stickBase
    val rest = layout.stickRest
    val held = touch?.takeIf { input.stickHeld }
    val centerX = held?.centerX ?: (rest.centerX - layout.stickZone.left)
    val centerY = held?.centerY ?: (rest.centerY - layout.stickZone.top)
    Box(
        modifier = modifier.pointerInput(input) {
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                val pointer = down.id.value
                if (!input.stickDown(pointer)) return@awaitEachGesture
                down.consume()
                haptic.performHapticFeedback(HapticFeedbackType.VirtualKey)
                val zone = current.stickZone
                val local = TouchRect(0f, 0f, zone.width, zone.height)
                val (cx, cy) = stickCenter(down.position.x.toDp().value, down.position.y.toDp().value, local, current.stickBase)
                val radius = current.stickBase / 2f
                val follow = { change: PointerInputChange ->
                    val (x, y) = stickPush(change.position.x.toDp().value, change.position.y.toDp().value, cx, cy, radius)
                    input.stickMove(pointer, x, y)
                    touch = StickTouch(cx, cy, cx + x * radius, cy - y * radius)
                }
                follow(down)
                try {
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) break
                        change.consume()
                        follow(change)
                    }
                } finally {
                    input.stickUp(pointer)
                    touch = null
                }
            }
        },
    ) {
        StickPart(x = centerX, y = centerY, size = base, opacity = opacity, held = false)
        StickPart(
            x = held?.knobX ?: centerX,
            y = held?.knobY ?: centerY,
            size = layout.stickKnob,
            opacity = opacity,
            held = held != null,
        )
    }
}

/** The stick's base or knob, a glass circle of [size] centered at [x], [y]. */
@Composable
private fun StickPart(x: Float, y: Float, size: Float, opacity: Float, held: Boolean) {
    val tokens = FsTheme.touchControls
    val colors = FsTheme.colors
    Box(
        Modifier
            .absoluteOffset(x = (x - size / 2f).dp, y = (y - size / 2f).dp)
            .size(size.dp)
            .graphicsLayer { alpha = if (held) lerp(opacity, 1f, tokens.pressedLift) else opacity }
            .clip(CircleShape)
            .background(if (held) colors.glassHigh else colors.glass)
            .border(
                width = if (held) tokens.ringWidth else FsTheme.focus.borderWidth,
                color = if (held) colors.accent else colors.glassBorder,
                shape = CircleShape,
            ),
    )
}

/**
 * Holds [control] on [input] from the finger's down to its lift (sliding off keeps it held, as on
 * a gamepad), with a light tick as it goes down. A canceled gesture lets go too.
 */
private fun Modifier.holdToPress(control: TouchControl, input: TouchControlsInput, onDown: () -> Unit): Modifier =
    this.then(
        Modifier.pointerInput(control, input) {
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                val pointer = down.id.value
                down.consume()
                if (input.press(control, pointer)) onDown()
                try {
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        change.consume()
                        if (!change.pressed) break
                    }
                } finally {
                    input.release(pointer)
                }
            }
        },
    )

@FsPreviews
@Composable
private fun TouchButtonPreview() {
    FsTheme {
        val tokens = FsTheme.touchControls
        Row(
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
            horizontalArrangement = Arrangement.spacedBy(tokens.gap),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TouchButton(TouchControl.A, pressed = false, opacity = 1f, modifier = Modifier.size(tokens.primaryButton))
            TouchButton(TouchControl.A, pressed = true, opacity = 1f, modifier = Modifier.size(tokens.primaryButton))
            TouchButton(TouchControl.Spin, pressed = false, opacity = 1f, modifier = Modifier.size(tokens.button))
            TouchButton(TouchControl.Z, pressed = false, opacity = 1f, modifier = Modifier.size(tokens.pillWidth, tokens.pillHeight))
            TouchButton(TouchControl.C, pressed = true, opacity = 1f, modifier = Modifier.size(tokens.pillWidth, tokens.pillHeight))
        }
    }
}
