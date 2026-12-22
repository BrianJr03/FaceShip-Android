package jr.brian.faceship.touch

import androidx.compose.runtime.Immutable
import kotlin.math.hypot
import kotlin.math.max

/** A rectangle in dp from the window's top left. */
@Immutable
data class TouchRect(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width: Float get() = right - left
    val height: Float get() = bottom - top
    val centerX: Float get() = (left + right) / 2f
    val centerY: Float get() = (top + bottom) / 2f

    fun overlaps(other: TouchRect): Boolean =
        left < other.right - EPSILON && other.left < right - EPSILON && top < other.bottom - EPSILON && other.top < bottom - EPSILON

    fun contains(other: TouchRect): Boolean =
        other.left >= left - EPSILON && other.top >= top - EPSILON && other.right <= right + EPSILON && other.bottom <= bottom + EPSILON

    fun contains(x: Float, y: Float): Boolean = x in left..right && y in top..bottom

    fun offset(dx: Float, dy: Float) = TouchRect(left + dx, top + dy, right + dx, bottom + dy)

    /** Moved, no more than needed, to lie inside [bounds] (its top left wins when it can't fit). */
    fun movedInside(bounds: TouchRect): TouchRect {
        val dx = when {
            right > bounds.right -> bounds.right - right
            else -> 0f
        }.let { if (left + it < bounds.left) bounds.left - left else it }
        val dy = when {
            bottom > bounds.bottom -> bounds.bottom - bottom
            else -> 0f
        }.let { if (top + it < bounds.top) bounds.top - top else it }
        return offset(dx, dy)
    }

    companion object {
        fun centered(x: Float, y: Float, width: Float, height: Float = width) =
            TouchRect(x - width / 2f, y - height / 2f, x + width / 2f, y + height / 2f)

        private const val EPSILON = 0.01f
    }
}

/**
 * Whether two parts overlap as drawn: round ones by their circles, so a diamond's neighbors can
 * sit closer than their squares allow, anything else by its rect.
 */
fun partsOverlap(a: TouchRect, aRound: Boolean, b: TouchRect, bRound: Boolean): Boolean = when {
    !a.overlaps(b) -> false
    aRound && bRound -> hypot(a.centerX - b.centerX, a.centerY - b.centerY) < (a.width + b.width) / 2f - OVERLAP_EPSILON
    aRound -> circleOverlaps(a, b)
    bRound -> circleOverlaps(b, a)
    else -> true
}

private fun circleOverlaps(circle: TouchRect, rect: TouchRect): Boolean {
    val x = circle.centerX.coerceIn(rect.left, rect.right)
    val y = circle.centerY.coerceIn(rect.top, rect.bottom)
    return hypot(circle.centerX - x, circle.centerY - y) < circle.width / 2f - OVERLAP_EPSILON
}

private const val OVERLAP_EPSILON = 0.01f

/** Room taken at each window edge, in dp: system bars, the cutout and the system gesture zones. */
@Immutable
data class TouchEdges(val left: Float = 0f, val top: Float = 0f, val right: Float = 0f, val bottom: Float = 0f)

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
