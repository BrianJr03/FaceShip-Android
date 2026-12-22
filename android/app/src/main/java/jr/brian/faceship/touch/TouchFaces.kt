package jr.brian.faceship.touch

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** A pressed control's glass: a little smaller, nearly opaque, raised, with an accent ring. */
@Composable
private fun Modifier.touchGlass(pressed: Boolean, opacity: Float, shape: Shape): Modifier {
    val tokens = FsTheme.touchControls
    val colors = FsTheme.colors
    val scale by animateFloatAsState(
        targetValue = if (pressed) tokens.pressedScale else 1f,
        animationSpec = FsTheme.motion.state(),
        label = "touchPress",
    )
    return graphicsLayer {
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
}

/**
 * One button with a plain text [label]: glass at [opacity] with a hairline, a circle or a [pill].
 * The [focal] one (A) has its label in the accent.
 */
@Composable
fun TouchButton(label: String, pill: Boolean, focal: Boolean, pressed: Boolean, opacity: Float, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    val style = FsTheme.typography.title
    Box(
        modifier = modifier
            .touchGlass(pressed, opacity, if (pill) FsTheme.shapes.pill else CircleShape)
            .padding(FsTheme.spacing.xs),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(
            text = label,
            style = style.copy(color = if (focal) colors.accent else colors.textPrimary),
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(maxFontSize = style.fontSize),
        )
    }
}

/** The D-pad: four glass arms around a plain middle, each pressed arm lit. */
@Composable
fun TouchDPadFace(pressed: Set<TouchControl>, opacity: Float, modifier: Modifier = Modifier) {
    Column(modifier) {
        Row(Modifier.weight(1f).fillMaxWidth()) {
            Spacer(Modifier.weight(1f))
            DPadArm(TouchControl.DpadUp, pressed, opacity)
            Spacer(Modifier.weight(1f))
        }
        Row(Modifier.weight(1f).fillMaxWidth()) {
            DPadArm(TouchControl.DpadLeft, pressed, opacity)
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .graphicsLayer { alpha = opacity }
                    .background(FsTheme.colors.glass),
            )
            DPadArm(TouchControl.DpadRight, pressed, opacity)
        }
        Row(Modifier.weight(1f).fillMaxWidth()) {
            Spacer(Modifier.weight(1f))
            DPadArm(TouchControl.DpadDown, pressed, opacity)
            Spacer(Modifier.weight(1f))
        }
    }
}

@Composable
private fun RowScope.DPadArm(direction: TouchControl, pressed: Set<TouchControl>, opacity: Float) {
    val down = direction in pressed
    val color = if (down) FsTheme.colors.accent else FsTheme.colors.textPrimary
    Box(
        modifier = Modifier
            .weight(1f)
            .fillMaxHeight()
            .touchGlass(down, opacity, FsTheme.shapes.small),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.fillMaxSize(ARROW_SHARE)) {
            val w = size.width
            val h = size.height
            val path = Path().apply {
                when (direction) {
                    TouchControl.DpadUp -> { moveTo(w / 2f, 0f); lineTo(w, h); lineTo(0f, h) }
                    TouchControl.DpadDown -> { moveTo(0f, 0f); lineTo(w, 0f); lineTo(w / 2f, h) }
                    TouchControl.DpadLeft -> { moveTo(0f, h / 2f); lineTo(w, 0f); lineTo(w, h) }
                    else -> { moveTo(0f, 0f); lineTo(w, h / 2f); lineTo(0f, h) }
                }
                close()
            }
            drawPath(path, color)
        }
    }
}

/**
 * A stick: a glass base of [base] dp centered at [centerX], [centerY] and its knob of [knob] dp at
 * [knobX], [knobY], from the part's top left; [held], both lift and the knob gets the accent ring.
 */
@Composable
fun TouchStickFace(
    centerX: Float,
    centerY: Float,
    knobX: Float,
    knobY: Float,
    base: Float,
    knob: Float,
    held: Boolean,
    opacity: Float,
    modifier: Modifier = Modifier,
) {
    Box(modifier) {
        StickPart(x = centerX, y = centerY, size = base, opacity = opacity, held = false)
        StickPart(x = knobX, y = knobY, size = knob, opacity = opacity, held = held)
    }
}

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

private const val ARROW_SHARE = 0.36f

@FsPreviews
@Composable
private fun TouchFacesPreview() {
    FsTheme {
        val tokens = FsTheme.touchControls
        Row(
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
            horizontalArrangement = Arrangement.spacedBy(tokens.gap),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TouchButton(stringResource(R.string.touch_button_a), pill = false, focal = true, pressed = false, opacity = 1f, modifier = Modifier.size(tokens.faceButton))
            TouchButton(stringResource(R.string.touch_button_b), pill = false, focal = false, pressed = true, opacity = 1f, modifier = Modifier.size(tokens.faceButton))
            TouchButton(
                stringResource(R.string.touch_button_rt),
                pill = true,
                focal = false,
                pressed = false,
                opacity = 1f,
                modifier = Modifier.size(tokens.shoulderWidth, tokens.shoulderHeight),
            )
            TouchButton(
                stringResource(R.string.touch_button_start),
                pill = true,
                focal = false,
                pressed = false,
                opacity = 1f,
                modifier = Modifier.size(tokens.menuWidth, tokens.menuHeight),
            )
            TouchDPadFace(pressed = setOf(TouchControl.DpadLeft), opacity = 1f, modifier = Modifier.size(tokens.dpad))
            val stick = tokens.rightStick.value
            TouchStickFace(
                centerX = stick / 2f,
                centerY = stick / 2f,
                knobX = stick * 0.7f,
                knobY = stick * 0.35f,
                base = stick,
                knob = stick * tokens.knobShare,
                held = true,
                opacity = 1f,
                modifier = Modifier.size(tokens.rightStick),
            )
        }
    }
}
