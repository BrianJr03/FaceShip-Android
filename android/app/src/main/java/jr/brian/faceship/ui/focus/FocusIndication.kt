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
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.util.lerp
import jr.brian.faceship.ui.system.fsSafeDrawing
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The gamepad focus look, driven by [interactionSource] (the one passed to [focusControl]): a gold
 * ring outside [shape], a warm glow behind it and a [scale] lift. Animates with the focus motion
 * token and snaps under reduced motion. Place it before the control's clip and background; the
 * ring and glow draw outside the bounds, so parents need [FsFocus.ringGap] + [FsFocus.ringWidth]
 * of room (the glow may fade past that). In Galaxy a Star Pointer ([focusPip]) sits on the ring's
 * top end corner within that same room.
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
    }.focusPip { progress }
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
 * [LocalFocusRoom] adds room for neighbors that must show with it (a header above, a hint below),
 * or the top of the item it sits in ([FocusRoom.toTopOf]). [focusControl] applies it, so every
 * gamepad control has it.
 */
fun Modifier.bringIntoViewOnFocus(key: Any? = null): Modifier = composed {
    val requester = remember { BringIntoViewRequester() }
    var focused by remember { mutableStateOf(false) }
    var size by remember { mutableStateOf(IntSize.Zero) }
    var placed by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val density = LocalDensity.current
    val insets = WindowInsets.fsSafeDrawing
    val spacing = FsTheme.spacing
    val room = LocalFocusRoom.current
    val above = insets.getTop(density) + with(density) { (spacing.xl + room.above).toPx() }
    val below = insets.getBottom(density) + with(density) { (listEndMargin() + room.below).toPx() }
    val side = with(density) { focusEdgeRoom().toPx() }
    LaunchedEffect(focused, key) {
        if (!focused) return@LaunchedEffect
        val toTop = room.toTopOf?.roomAbove(placed, size.height.toFloat(), above, below) ?: 0f
        requester.bringIntoView(focusClearance(size.toSize(), above + toTop, below, side))
    }
    bringIntoViewRequester(requester)
        .onSizeChanged { size = it }
        .onPlaced { placed = it }
        .onFocusChanged { focused = it.hasFocus }
}

/**
 * Extra room [bringIntoViewOnFocus] asks for around the controls inside it: the height of the
 * items [above] (a list's header, so its first row scrolls the list fully up) or [below] (a hint
 * line) that must come into view with them, or everything above them in the item [toTopOf] marks.
 */
@Immutable
data class FocusRoom(val above: Dp = 0.dp, val below: Dp = 0.dp, val toTopOf: FocusTop? = null)

/**
 * A list item whose controls bring its top into view with them, so moving focus into it from below
 * shows it whole (a cover above its buttons), as far as the list's [viewport] height (px) still
 * fits the focused control. Mark the item with [focusTop] and pass it as [FocusRoom.toTopOf].
 */
@Stable
class FocusTop(private val viewport: () -> Int) {
    internal var item: LayoutCoordinates? = null

    internal fun roomAbove(control: LayoutCoordinates?, height: Float, above: Float, below: Float): Float {
        val item = item ?: return 0f
        if (control == null || !item.isAttached || !control.isAttached) return 0f
        val offset = item.localPositionOf(control, Offset.Zero).y
        return roomToItemTop(offset, height, above, below, viewport().toFloat())
    }
}

/** Marks the item [top] stands for. */
fun Modifier.focusTop(top: FocusTop): Modifier = onPlaced { top.item = it }

/**
 * The room above a control [offset] px below its item's top that brings the whole item into view,
 * cut down so the control of [height] with its [above] and [below] room still fits [viewport].
 */
internal fun roomToItemTop(offset: Float, height: Float, above: Float, below: Float, viewport: Float): Float =
    offset.coerceAtMost(viewport - above - below - height).coerceAtLeast(0f)

val LocalFocusRoom = compositionLocalOf { FocusRoom() }

/**
 * Keeps a list that scrolls under the status bar from drawing there: its content is clipped below
 * the top safe drawing inset, so items scrolled past it never cover the clock and system icons.
 * Layout and scrolling are unchanged, so [fsScreenPadding] still lets the first item start clear.
 */
fun Modifier.clipBelowStatusBar(): Modifier = composed {
    val top = WindowInsets.fsSafeDrawing.getTop(LocalDensity.current).toFloat()
    drawWithContent { clipRect(top = top) { this@drawWithContent.drawContent() } }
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
    val insets = WindowInsets.fsSafeDrawing.asPaddingValues()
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
