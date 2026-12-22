package jr.brian.faceship.touch

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics

/**
 * One part of the pad, filling its view (which is exactly the part's rect in [layout]), live on
 * [input]. Hidden from accessibility, as the game itself is.
 */
@Composable
fun TouchPartControl(part: TouchPart, layout: TouchLayout, input: TouchControlsInput, opacity: Float, modifier: Modifier = Modifier) {
    val partModifier = modifier.fillMaxSize().clearAndSetSemantics {}
    val control = part.control
    when {
        part == TouchPart.LeftStick -> FloatingStick(layout, input, opacity, partModifier)
        part == TouchPart.RightStick -> FixedStick(layout, input, opacity, partModifier)
        part == TouchPart.DPad -> DPadControl(layout, input, opacity, partModifier)
        control != null -> ButtonControl(part, control, input, opacity, partModifier)
    }
}

@Composable
private fun ButtonControl(part: TouchPart, control: TouchControl, input: TouchControlsInput, opacity: Float, modifier: Modifier) {
    val haptic = LocalHapticFeedback.current
    TouchButton(
        label = stringResource(part.labelRes),
        pill = part.shape == TouchShape.Pill,
        focal = part == TouchPart.A,
        pressed = control in input.pressed,
        opacity = opacity,
        modifier = modifier.holdToPress(control, input) { haptic.performHapticFeedback(HapticFeedbackType.VirtualKey) },
    )
}

/** A finger's place on a stick, in dp from the part's top left. */
private data class StickTouch(val centerX: Float, val centerY: Float, val knobX: Float, val knobY: Float)

/** A touch anywhere in the zone brings the base under the thumb; at rest it waits in the bottom left. */
@Composable
private fun FloatingStick(layout: TouchLayout, input: TouchControlsInput, opacity: Float, modifier: Modifier) {
    val zone = layout.rect(TouchPart.LeftStick)
    val rest = layout.stickRest
    var touch by remember { mutableStateOf<StickTouch?>(null) }
    val held = touch?.takeIf { input.isHeld(TouchStick.Left) }
    val centerX = held?.centerX ?: (rest.centerX - zone.left)
    val centerY = held?.centerY ?: (rest.centerY - zone.top)
    Box(modifier.stickGestures(TouchStick.Left, layout, input, floating = true) { touch = it }) {
        TouchStickFace(
            centerX = centerX,
            centerY = centerY,
            knobX = held?.knobX ?: centerX,
            knobY = held?.knobY ?: centerY,
            base = layout.stickBase(TouchPart.LeftStick),
            knob = layout.stickKnob(TouchPart.LeftStick),
            held = held != null,
            opacity = opacity,
        )
    }
}

/** Always where it is drawn: a touch pushes it from its center. */
@Composable
private fun FixedStick(layout: TouchLayout, input: TouchControlsInput, opacity: Float, modifier: Modifier) {
    val rect = layout.rect(TouchPart.RightStick)
    var touch by remember { mutableStateOf<StickTouch?>(null) }
    val held = touch?.takeIf { input.isHeld(TouchStick.Right) }
    Box(modifier.stickGestures(TouchStick.Right, layout, input, floating = false) { touch = it }) {
        TouchStickFace(
            centerX = rect.width / 2f,
            centerY = rect.height / 2f,
            knobX = held?.knobX ?: (rect.width / 2f),
            knobY = held?.knobY ?: (rect.height / 2f),
            base = layout.stickBase(TouchPart.RightStick),
            knob = layout.stickKnob(TouchPart.RightStick),
            held = held != null,
            opacity = opacity,
        )
    }
}

/**
 * Holds [stick] from a finger's down to its lift, pushing it by where the finger is over the
 * base: a [floating] base comes under the finger first, kept whole in the part.
 */
@Composable
private fun Modifier.stickGestures(
    stick: TouchStick,
    layout: TouchLayout,
    input: TouchControlsInput,
    floating: Boolean,
    onTouch: (StickTouch?) -> Unit,
): Modifier {
    val haptic = LocalHapticFeedback.current
    val current by rememberUpdatedState(layout)
    val part = if (stick == TouchStick.Left) TouchPart.LeftStick else TouchPart.RightStick
    return pointerInput(stick, input) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val pointer = down.id.value
            if (!input.stickDown(stick, pointer)) return@awaitEachGesture
            down.consume()
            haptic.performHapticFeedback(HapticFeedbackType.VirtualKey)
            val rect = current.rect(part)
            val base = current.stickBase(part)
            val (cx, cy) = if (floating) {
                stickCenter(down.position.x.toDp().value, down.position.y.toDp().value, TouchRect(0f, 0f, rect.width, rect.height), base)
            } else {
                rect.width / 2f to rect.height / 2f
            }
            val radius = base / 2f
            val follow = { change: PointerInputChange ->
                val (x, y) = stickPush(change.position.x.toDp().value, change.position.y.toDp().value, cx, cy, radius)
                input.stickMove(stick, pointer, x, y)
                onTouch(StickTouch(cx, cy, cx + x * radius, cy - y * radius))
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
                input.stickUp(stick, pointer)
                onTouch(null)
            }
        }
    }
}

/** Each finger presses the arm it is over, sliding between arms as on a real D-pad. */
@Composable
private fun DPadControl(layout: TouchLayout, input: TouchControlsInput, opacity: Float, modifier: Modifier) {
    val haptic = LocalHapticFeedback.current
    val current by rememberUpdatedState(layout)
    TouchDPadFace(
        pressed = input.pressed,
        opacity = opacity,
        modifier = modifier.pointerInput(input) {
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                val pointer = down.id.value
                down.consume()
                val direction = { change: PointerInputChange ->
                    val size = current.rect(TouchPart.DPad).width
                    dpadDirection(change.position.x.toDp().value, change.position.y.toDp().value, size, current.dpadDeadShare)
                }
                if (input.slide(pointer, direction(down))) haptic.performHapticFeedback(HapticFeedbackType.VirtualKey)
                try {
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        change.consume()
                        if (!change.pressed) break
                        if (input.slide(pointer, direction(change))) haptic.performHapticFeedback(HapticFeedbackType.VirtualKey)
                    }
                } finally {
                    input.release(pointer)
                }
            }
        },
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
