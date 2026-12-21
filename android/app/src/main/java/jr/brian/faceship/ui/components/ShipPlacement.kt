package jr.brian.faceship.ui.components

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import jr.brian.faceship.settings.ShipSize
import jr.brian.faceship.ui.theme.FsSky
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.roundToInt

/**
 * Where the [HeroMark] sits on screens that draw it: [position] is the saved spot as shares (0 to 1)
 * of the room it can move in, or null for the bottom end corner; [size] is the player's ship size;
 * [onMoved] saves a spot when a drag ends.
 */
@Immutable
data class ShipPlacement(
    val position: Offset? = null,
    val size: ShipSize = ShipSize.Large,
    val onMoved: (Offset) -> Unit = {},
)

/** The [HeroMark]'s scale for [size]: Large is the full mark. */
fun FsSky.shipScale(size: ShipSize): Float = when (size) {
    ShipSize.Small -> shipScaleSmall
    ShipSize.Medium -> shipScaleMedium
    ShipSize.Large -> 1f
}

/**
 * Where the mark's top left can go on a [screen] for a mark of [mark] size: the screen less the
 * mark, never negative. A saved share times this room keeps any size fully on screen.
 */
internal fun shipRoom(screen: Size, mark: Size) = Size(
    width = (screen.width - mark.width).coerceAtLeast(0f),
    height = (screen.height - mark.height).coerceAtLeast(0f),
)

/** [topLeft] kept inside [room]. */
internal fun clampToRoom(topLeft: Offset, room: Size) =
    Offset(topLeft.x.coerceIn(0f, room.width), topLeft.y.coerceIn(0f, room.height))

/** A saved [share] of [room] as the mark's top left, clamped so an old or odd share stays on screen. */
internal fun shareToTopLeft(share: Offset, room: Size) = clampToRoom(Offset(share.x * room.width, share.y * room.height), room)

val LocalShipPlacement = staticCompositionLocalOf { ShipPlacement() }

/**
 * Where the resting [HeroMark] must not sit: [rect] (window coordinates) is set by content that
 * wears [shipKeepOut], [origin] is the ship layer's own place in the window.
 */
@Stable
internal class ShipKeepOut {
    var rect: Rect? by mutableStateOf(null)
    var origin: Offset by mutableStateOf(Offset.Zero)

    /** [rect] in the ship layer's coordinates. */
    val local: Rect? get() = rect?.translate(-origin)
}

internal val LocalShipKeepOut = staticCompositionLocalOf<ShipKeepOut?> { null }

/**
 * Keeps the ship off this content (a card's title and buttons, say) on a ground that draws it;
 * the ship then rests just below it, or above when there is no room below. One area per screen.
 */
fun Modifier.shipKeepOut(): Modifier = composed {
    val keepOut = LocalShipKeepOut.current
    if (keepOut == null) {
        Modifier
    } else {
        DisposableEffect(keepOut) { onDispose { keepOut.rect = null } }
        Modifier.onGloballyPositioned { keepOut.rect = it.boundsInWindow() }
    }
}

/**
 * The resting [topLeft] of a [mark] moved clear of [keepOut], [gap] away: below it, else above it,
 * else left where it is when neither fits in [room] (the top lefts that keep it on screen).
 */
internal fun clearOf(topLeft: Offset, mark: Size, keepOut: Rect?, room: Size, gap: Float): Offset {
    if (keepOut == null || keepOut.isEmpty || !Rect(topLeft, mark).overlaps(keepOut)) return topLeft
    val below = keepOut.bottom + gap
    if (below <= room.height) return Offset(topLeft.x, below)
    val above = keepOut.top - gap - mark.height
    if (above >= 0f) return Offset(topLeft.x, above)
    return topLeft
}

/** The mark's last layout, read by the drag, and the spot it is dragged to or was just let go at. */
@Stable
internal class ShipDrag {
    /** Top left in pixels while a finger holds the mark. */
    var dragging: Offset? by mutableStateOf(null)

    /** The spot just let go at, shown until the saved one arrives. */
    var held: Offset? by mutableStateOf(null)

    var bounds: Rect = Rect.Zero
    var room: Size = Size.Zero

    fun clamp(topLeft: Offset) = clampToRoom(topLeft, room)

    fun share(topLeft: Offset) = Offset(
        x = if (room.width > 0f) topLeft.x / room.width else 0f,
        y = if (room.height > 0f) topLeft.y / room.height else 0f,
    )
}

@Composable
internal fun rememberShipDrag(): ShipDrag {
    val drag = remember { ShipDrag() }
    val saved = LocalShipPlacement.current.position
    LaunchedEffect(saved) { drag.held = null }
    return drag
}

/**
 * Lets a finger move the mark from anywhere it shows, even under content: the drag listens ahead of
 * the content, so a tap on the mark still reaches what is drawn over it, and only a drag past the
 * touch slop is the mark's. Never takes focus.
 */
internal fun Modifier.shipDragGesture(drag: ShipDrag, onMoved: () -> (Offset) -> Unit): Modifier =
    pointerInput(drag) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            if (!drag.bounds.contains(down.position)) return@awaitEachGesture
            val start = drag.bounds.topLeft
            var moved = Offset.Zero
            var dragging = false
            try {
                while (true) {
                    val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id } ?: break
                    moved += change.positionChangeIgnoreConsumed()
                    if (!dragging && moved.getDistance() > viewConfiguration.touchSlop) dragging = true
                    if (dragging) {
                        change.consume()
                        drag.dragging = drag.clamp(start + moved)
                    }
                    if (!change.pressed) break
                }
            } finally {
                drag.dragging?.let { topLeft ->
                    val share = drag.share(topLeft)
                    drag.held = share
                    drag.dragging = null
                    onMoved()(share)
                }
            }
        }
    }

/**
 * Fills the screen and places the [HeroMark]: where a finger drags it, else the saved spot, else
 * the bottom end corner clear of the system bars, and at rest moved clear of [keepOut]. Always
 * fully on screen.
 */
@Composable
internal fun ShipLayer(drag: ShipDrag, keepOut: ShipKeepOut, modifier: Modifier = Modifier) {
    val placement = LocalShipPlacement.current
    val saved = placement.position
    val scale = FsTheme.sky.shipScale(placement.size)
    val insets = WindowInsets.safeDrawing
    val gap = FsTheme.spacing.sm
    Layout(
        content = { HeroMark(scale = scale) },
        modifier = modifier.onGloballyPositioned { keepOut.origin = it.positionInWindow() },
    ) { measurables, constraints ->
        val mark = measurables.single().measure(Constraints())
        layout(constraints.maxWidth, constraints.maxHeight) {
            val room = shipRoom(
                screen = Size(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat()),
                mark = Size(mark.width.toFloat(), mark.height.toFloat()),
            )
            drag.room = room
            val pad = gap.toPx()
            val corner = Offset(
                x = if (layoutDirection == LayoutDirection.Ltr) {
                    room.width - insets.getRight(this@Layout, layoutDirection) - pad
                } else {
                    insets.getLeft(this@Layout, layoutDirection) + pad
                },
                y = room.height - insets.getBottom(this@Layout) - pad,
            )
            val share = drag.held ?: saved
            val markSize = Size(mark.width.toFloat(), mark.height.toFloat())
            val topLeft = drag.dragging?.let(drag::clamp) ?: clearOf(
                topLeft = drag.clamp(share?.let { shareToTopLeft(it, room) } ?: corner),
                mark = markSize,
                keepOut = keepOut.local,
                room = room,
                gap = pad,
            )
            drag.bounds = Rect(topLeft, markSize)
            mark.place(topLeft.x.roundToInt(), topLeft.y.roundToInt())
        }
    }
}

/** The current [ShipPlacement.onMoved], for a gesture that outlives recompositions. */
@Composable
internal fun rememberShipOnMoved(): () -> (Offset) -> Unit {
    val onMoved by rememberUpdatedState(LocalShipPlacement.current.onMoved)
    return { onMoved }
}
