package jr.brian.faceship.ui.components

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.roundToInt

/**
 * Where the [HeroMark] sits on screens that draw it: [position] is the saved spot as shares (0 to 1)
 * of the room it can move in, or null for the bottom end corner; [onMoved] saves a spot when a drag ends.
 */
@Immutable
data class ShipPlacement(val position: Offset? = null, val onMoved: (Offset) -> Unit = {})

val LocalShipPlacement = staticCompositionLocalOf { ShipPlacement() }

/** The mark's last layout, read by the drag, and the spot it is dragged to or was just let go at. */
@Stable
internal class ShipDrag {
    /** Top left in pixels while a finger holds the mark. */
    var dragging: Offset? by mutableStateOf(null)

    /** The spot just let go at, shown until the saved one arrives. */
    var held: Offset? by mutableStateOf(null)

    var bounds: Rect = Rect.Zero
    var room: Size = Size.Zero

    fun clamp(topLeft: Offset) = Offset(topLeft.x.coerceIn(0f, room.width), topLeft.y.coerceIn(0f, room.height))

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
 * the bottom end corner clear of the system bars. Always fully on screen.
 */
@Composable
internal fun ShipLayer(drag: ShipDrag, modifier: Modifier = Modifier) {
    val saved = LocalShipPlacement.current.position
    val insets = WindowInsets.safeDrawing
    val gap = FsTheme.spacing.sm
    Layout(content = { HeroMark() }, modifier = modifier) { measurables, constraints ->
        val mark = measurables.single().measure(Constraints())
        layout(constraints.maxWidth, constraints.maxHeight) {
            val room = Size(
                width = (constraints.maxWidth - mark.width).coerceAtLeast(0).toFloat(),
                height = (constraints.maxHeight - mark.height).coerceAtLeast(0).toFloat(),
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
            val topLeft = drag.clamp(drag.dragging ?: share?.let { Offset(it.x * room.width, it.y * room.height) } ?: corner)
            drag.bounds = Rect(topLeft, Size(mark.width.toFloat(), mark.height.toFloat()))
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
