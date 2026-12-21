package jr.brian.faceship.ui.focus

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.util.lerp
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The gamepad focus look, driven by [interactionSource] (the one passed to [focusControl]): an
 * accent ring outside [shape], a soft tinted shadow and a [scale] lift. Animates with the focus
 * motion token and snaps under reduced motion. Place it before the control's clip and background;
 * the ring draws outside the bounds, so parents need [FsFocus.ringGap] + [FsFocus.ringWidth] of room.
 */
fun Modifier.fsFocusIndication(
    interactionSource: InteractionSource,
    shape: Shape,
    scale: Float,
): Modifier = composed {
    val focused by interactionSource.collectIsFocusedAsState()
    val colors = FsTheme.colors
    val focus = FsTheme.focus
    val elevation = FsTheme.elevation
    val progress by animateFloatAsState(
        targetValue = if (focused) 1f else 0f,
        animationSpec = FsTheme.motion.focus(),
        label = "focusProgress",
    )
    val shadowColor = colors.shadow.copy(alpha = elevation.shadowAlpha)
    graphicsLayer {
        val s = lerp(1f, scale, progress)
        scaleX = s
        scaleY = s
        shadowElevation = elevation.focused.toPx() * progress
        this.shape = shape
        ambientShadowColor = shadowColor
        spotShadowColor = shadowColor
    }.drawBehind {
        if (progress <= 0f) return@drawBehind
        val stroke = focus.ringWidth.toPx()
        val inset = focus.ringGap.toPx() + stroke / 2f
        val ring = shape.createOutline(
            Size(size.width + inset * 2f, size.height + inset * 2f),
            layoutDirection,
            this,
        )
        translate(-inset, -inset) {
            drawOutline(ring, colors.accent.copy(alpha = progress), style = Stroke(stroke))
        }
    }
}

/** A control's fill: [rest] normally, [focused] (the raised surface) while it has focus. */
@Composable
fun animateFocusFill(focused: Boolean, rest: Color, focusedColor: Color): State<Color> =
    animateColorAsState(
        targetValue = if (focused) focusedColor else rest,
        animationSpec = FsTheme.motion.focus(),
        label = "focusFill",
    )

/**
 * Scrolls the control into view when D-pad focus lands on it inside a scrolling container, and
 * again whenever [key] changes while it has focus (a row that moved in its list). It asks for
 * room above and below it too (the safe drawing insets plus the screen margin), so the focus
 * ring, the scale lift and its card's edge stay clear of the system bars at either end of a list.
 */
fun Modifier.bringIntoViewOnFocus(key: Any? = null): Modifier = composed {
    val requester = remember { BringIntoViewRequester() }
    var focused by remember { mutableStateOf(false) }
    var size by remember { mutableStateOf(IntSize.Zero) }
    val density = LocalDensity.current
    val insets = WindowInsets.safeDrawing
    val margin = with(density) { FsTheme.spacing.xl.toPx() }
    val above = insets.getTop(density) + margin
    val below = insets.getBottom(density) + margin
    LaunchedEffect(focused, key) {
        if (focused) requester.bringIntoView(focusClearance(size.toSize(), above, below))
    }
    bringIntoViewRequester(requester)
        .onSizeChanged { size = it }
        .onFocusChanged { focused = it.hasFocus }
}

/** The control's bounds ([size]) grown by [above] and [below], in its own coordinates. */
internal fun focusClearance(size: Size, above: Float, below: Float): Rect =
    Rect(left = 0f, top = -above, right = size.width, bottom = size.height + below)
