package jr.brian.faceship.ui.focus

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.dropShadow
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
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.util.lerp
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The gamepad focus look, driven by [interactionSource] (the one passed to [focusControl]): a gold
 * ring outside [shape], a warm glow behind it and a [scale] lift. Animates with the focus motion
 * token and snaps under reduced motion. Place it before the control's clip and background; the
 * ring and glow draw outside the bounds, so parents need [FsFocus.ringGap] + [FsFocus.ringWidth]
 * of room (the glow may fade past that).
 */
fun Modifier.fsFocusIndication(
    interactionSource: InteractionSource,
    shape: Shape,
    scale: Float,
): Modifier = composed {
    val focused by interactionSource.collectIsFocusedAsState()
    val colors = FsTheme.colors
    val focus = FsTheme.focus
    val progress by animateFloatAsState(
        targetValue = if (focused) 1f else 0f,
        animationSpec = FsTheme.motion.focus(),
        label = "focusProgress",
    )
    graphicsLayer {
        val s = lerp(1f, scale, progress)
        scaleX = s
        scaleY = s
    }.dropShadow(shape) {
        radius = focus.glowRadius.toPx()
        spread = focus.glowSpread.toPx()
        color = colors.focusGlow
        alpha = focus.glowAlpha * progress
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
            drawOutline(ring, colors.focusRing.copy(alpha = progress), style = Stroke(stroke))
        }
    }
}

/** A control's fill: [rest] normally, [focusedColor] (the raised step) while it has focus. */
@Composable
fun animateFocusFill(focused: Boolean, rest: Color, focusedColor: Color): State<Color> =
    animateColorAsState(
        targetValue = if (focused) focusedColor else rest,
        animationSpec = FsTheme.motion.focus(),
        label = "focusFill",
    )

/**
 * Scrolls the control into view when D-pad focus lands on it inside a scrolling container, and
 * again whenever [key] changes while it has focus (a row that moved in its list). It asks for the
 * same room around it that [fsScreenPadding] leaves at a list's ends (the safe drawing insets plus
 * the screen margin, more below), and [focusEdgeRoom] at the sides of a row, so the focus ring,
 * the scale lift and its card's edge stay clear of the system bars at either end of a list.
 * [focusControl] applies it, so every gamepad control has it.
 */
fun Modifier.bringIntoViewOnFocus(key: Any? = null): Modifier = composed {
    val requester = remember { BringIntoViewRequester() }
    var focused by remember { mutableStateOf(false) }
    var size by remember { mutableStateOf(IntSize.Zero) }
    val density = LocalDensity.current
    val insets = WindowInsets.safeDrawing
    val spacing = FsTheme.spacing
    val above = insets.getTop(density) + with(density) { spacing.xl.toPx() }
    val below = insets.getBottom(density) + with(density) { listEndMargin().toPx() }
    val side = with(density) { focusEdgeRoom().toPx() }
    LaunchedEffect(focused, key) {
        if (focused) requester.bringIntoView(focusClearance(size.toSize(), above, below, side))
    }
    bringIntoViewRequester(requester)
        .onSizeChanged { size = it }
        .onFocusChanged { focused = it.hasFocus }
}

/**
 * Room at the start and end of a horizontal row of focusable tiles or chips: the focus ring plus
 * the scale lift, so the first and last ones are never clipped by the row.
 */
@Composable
@ReadOnlyComposable
fun focusEdgeRoom(): Dp = FsTheme.focus.ringGap + FsTheme.focus.ringWidth + FsTheme.spacing.sm

/** The margin after a list's last item, a bit more than at the top so it never sits on the edge. */
@Composable
@ReadOnlyComposable
fun listEndMargin(): Dp = FsTheme.spacing.xxxl

/**
 * Content padding for a full-screen scrolling list: the safe drawing insets plus the screen margin
 * ([listEndMargin] at the bottom), the same room [bringIntoViewOnFocus] asks for.
 */
@Composable
fun fsScreenPadding(): PaddingValues {
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val direction = LocalLayoutDirection.current
    val margin = FsTheme.spacing.xl
    return PaddingValues(
        start = insets.calculateStartPadding(direction) + margin,
        top = insets.calculateTopPadding() + margin,
        end = insets.calculateEndPadding(direction) + margin,
        bottom = insets.calculateBottomPadding() + listEndMargin(),
    )
}

/** The control's bounds ([size]) grown by [above], [below] and [side], in its own coordinates. */
internal fun focusClearance(size: Size, above: Float, below: Float, side: Float = 0f): Rect =
    Rect(left = 0f - side, top = 0f - above, right = size.width + side, bottom = size.height + below)
