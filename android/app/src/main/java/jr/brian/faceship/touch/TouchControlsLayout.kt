package jr.brian.faceship.touch

import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsTouchControls
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** How a button is drawn: the focal circle, a circle, or a pill for the Nunchuk's shoulders. */
enum class TouchShape { Primary, Circle, Pill }

/** The buttons over the game, with the Remote input each one gives ([DefaultRemoteMap]). */
enum class TouchControl(val input: RemoteInput, @param:StringRes val labelRes: Int, val shape: TouchShape) {
    A(RemoteInput.A, R.string.touch_button_a, TouchShape.Primary),
    B(RemoteInput.B, R.string.touch_button_b, TouchShape.Circle),
    Z(RemoteInput.Z, R.string.touch_button_z, TouchShape.Pill),
    C(RemoteInput.C, R.string.touch_button_c, TouchShape.Pill),
    Plus(RemoteInput.PLUS, R.string.touch_button_plus, TouchShape.Circle),
    Spin(RemoteInput.SHAKE, R.string.touch_button_spin, TouchShape.Circle),
    ;

    /** What the virtual pad gets while this is held. */
    val pad: TouchPadControl get() = checkNotNull(DefaultRemoteMap.primary[input])
}

/** A rectangle in dp from the window's top left. */
@Immutable
data class TouchRect(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width: Float get() = right - left
    val height: Float get() = bottom - top
    val centerX: Float get() = (left + right) / 2f
    val centerY: Float get() = (top + bottom) / 2f

    fun overlaps(other: TouchRect): Boolean =
        left < other.right && other.left < right && top < other.bottom && other.top < bottom

    fun contains(other: TouchRect): Boolean =
        other.left >= left - EPSILON && other.top >= top - EPSILON && other.right <= right + EPSILON && other.bottom <= bottom + EPSILON

    companion object {
        fun centered(x: Float, y: Float, width: Float, height: Float = width) =
            TouchRect(x - width / 2f, y - height / 2f, x + width / 2f, y + height / 2f)

        fun bounds(rects: Collection<TouchRect>): TouchRect = TouchRect(
            rects.minOf { it.left },
            rects.minOf { it.top },
            rects.maxOf { it.right },
            rects.maxOf { it.bottom },
        )

        private const val EPSILON = 0.01f
    }
}

/** Room taken at each window edge, in dp: system bars, the cutout and the system gesture zones. */
@Immutable
data class TouchEdges(val left: Float = 0f, val top: Float = 0f, val right: Float = 0f, val bottom: Float = 0f)

/**
 * Where the controls go in a window [width] x [height] dp. [stickZone] is where a touch brings the
 * floating stick (its base rests at the zone's bottom left until then); [buttons] sit in the
 * bottom right, below the pause button's corner. [safe] is the window less [TouchEdges] and the
 * edge margin, which everything stays inside.
 */
@Immutable
data class TouchLayout(
    val width: Float,
    val height: Float,
    val safe: TouchRect,
    val stickZone: TouchRect,
    val stickBase: Float,
    val stickKnob: Float,
    val buttons: Map<TouchControl, TouchRect>,
) {
    val buttonsBounds: TouchRect get() = TouchRect.bounds(buttons.values)

    /** The stick's base before a touch: in the zone's bottom left corner. */
    val stickRest: TouchRect
        get() = TouchRect(stickZone.left, stickZone.bottom - stickBase, stickZone.left + stickBase, stickZone.bottom)
}

/**
 * The fixed layout for a window [width] x [height] dp with [edges] kept clear (insets as the game
 * window reports them, side and bottom gestures included so the stick never starts a back swipe).
 * The buttons shrink evenly, never below [FsTouchControls.minTarget], when the window is too short
 * for them under the pause button or too narrow for them beside the stick.
 *
 * ```
 *                         (+)
 *              [ C ]
 *  zone        [ Z ]     (Spin)
 *  (stick)      (B)    ( A )
 * ```
 */
fun touchControlsLayout(width: Float, height: Float, edges: TouchEdges, tokens: FsTouchControls): TouchLayout {
    val margin = tokens.edgeMargin.value
    val safe = TouchRect(edges.left + margin, edges.top + margin, width - edges.right - margin, height - edges.bottom - margin)
    val large = min(width, height) >= tokens.largeScreenMin.value
    val base = if (large) tokens.stickBaseLarge.value else tokens.stickBase.value
    val knob = if (large) tokens.stickKnobLarge.value else tokens.stickKnob.value

    val natural = buttonRects(safe.right, safe.bottom, tokens, 1f)
    val naturalBounds = TouchRect.bounds(natural.values)
    val top = max(safe.top, edges.top + tokens.pauseReserve.value)
    val fitHeight = (safe.bottom - top) / naturalBounds.height
    val fitWidth = (safe.width - base - tokens.groupGap.value) / naturalBounds.width
    val smallest = min(tokens.pillHeight.value, tokens.button.value)
    val scale = minOf(1f, fitHeight, fitWidth).coerceAtLeast(tokens.minTarget.value / smallest)
    val buttons = if (scale == 1f) natural else buttonRects(safe.right, safe.bottom, tokens, scale)

    val bounds = TouchRect.bounds(buttons.values)
    val zoneWidth = minOf(
        safe.width * tokens.stickZoneShare,
        tokens.stickZoneMaxWidth.value,
        bounds.left - tokens.groupGap.value - safe.left,
    ).coerceAtLeast(base)
    val zoneHeight = min(safe.height * tokens.stickZoneHeightShare, tokens.stickZoneMaxHeight.value).coerceAtLeast(base)
    val zone = TouchRect(safe.left, safe.bottom - zoneHeight, safe.left + zoneWidth, safe.bottom)
    return TouchLayout(width, height, safe, zone, base, knob, buttons)
}

/** The buttons at [scale] with A's bottom right at [right], [bottom]. */
private fun buttonRects(right: Float, bottom: Float, tokens: FsTouchControls, scale: Float): Map<TouchControl, TouchRect> {
    val gap = tokens.gap.value * scale
    val primary = tokens.primaryButton.value * scale
    val button = tokens.button.value * scale
    val pillWidth = tokens.pillWidth.value * scale
    val pillHeight = tokens.pillHeight.value * scale
    val a = TouchRect(right - primary, bottom - primary, right, bottom)
    val b = TouchRect.centered(a.left - gap - button / 2f, a.centerY, button)
    val spin = TouchRect.centered(a.centerX, a.top - gap - button / 2f, button)
    val z = TouchRect(b.right - pillWidth, b.top - gap - pillHeight, b.right, b.top - gap)
    val c = TouchRect(z.left, z.top - gap - pillHeight, z.right, z.top - gap)
    val plus = TouchRect.centered(a.centerX, spin.top - gap - button / 2f, button)
    return mapOf(
        TouchControl.A to a,
        TouchControl.B to b,
        TouchControl.Spin to spin,
        TouchControl.Z to z,
        TouchControl.C to c,
        TouchControl.Plus to plus,
    )
}

/** Where a stick touch at [x], [y] puts the base's center: under the thumb, kept whole in [zone]. */
fun stickCenter(x: Float, y: Float, zone: TouchRect, base: Float): Pair<Float, Float> {
    val half = base / 2f
    return x.coerceIn(zone.left + half, max(zone.left + half, zone.right - half)) to
        y.coerceIn(zone.top + half, max(zone.top + half, zone.bottom - half))
}

/**
 * The stick's push for a thumb at [x], [y] over a base centered at [centerX], [centerY] with
 * [radius]: each axis -1 to 1, no longer than 1 together, y up as the pad reads it.
 */
fun stickPush(x: Float, y: Float, centerX: Float, centerY: Float, radius: Float): Pair<Float, Float> {
    if (radius <= 0f) return 0f to 0f
    val dx = (x - centerX) / radius
    val dy = (y - centerY) / radius
    val length = hypot(dx, dy)
    val scale = if (length > 1f) 1f / length else 1f
    return dx * scale to 0f - dy * scale
}
