package jr.brian.faceship.touch

import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsTouchControls
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/**
 * The window shapes a layout is kept for: the game is landscape only, so a phone (or a folded
 * foldable's cover screen), a larger screen (unfolded, a tablet) and an upright window, which
 * only a split screen gives.
 */
enum class TouchBucket(val key: String, @param:StringRes val labelRes: Int) {
    Phone("phone", R.string.touch_layout_bucket_phone),
    Large("large", R.string.touch_layout_bucket_large),
    Portrait("portrait", R.string.touch_layout_bucket_portrait),
    ;

    companion object {
        fun of(width: Float, height: Float, largeScreenMin: Float): TouchBucket = when {
            height > width -> Portrait
            min(width, height) >= largeScreenMin -> Large
            else -> Phone
        }

        fun fromKey(key: String): TouchBucket? = entries.firstOrNull { it.key == key }
    }
}

/** A part's size in dp. */
@Immutable
data class TouchSize(val width: Float, val height: Float) {
    operator fun times(scale: Float) = TouchSize(width * scale, height * scale)
}

/**
 * The game window the controls go in, [width] x [height] dp with [edges] kept clear (bars, the
 * cutout per the setting, and the side and bottom gesture zones, so no control starts a back
 * swipe). [safe] is the window less those and the edge margin; every control stays inside it and
 * out of [pauseCorner], the pause button's. [defaults] is the starting layout for this window.
 */
class TouchFrame(
    val width: Float,
    val height: Float,
    val edges: TouchEdges,
    val tokens: FsTouchControls,
    pauseAtLeft: Boolean = false,
) {
    val bucket: TouchBucket = TouchBucket.of(width, height, tokens.largeScreenMin.value)
    private val large = min(width, height) >= tokens.largeScreenMin.value

    val safe: TouchRect = tokens.edgeMargin.value.let { margin ->
        TouchRect(edges.left + margin, edges.top + margin, width - edges.right - margin, height - edges.bottom - margin)
    }

    val pauseCorner: TouchRect = tokens.pauseReserve.value.let { reserve ->
        if (pauseAtLeft) {
            TouchRect(0f, 0f, edges.left + reserve, edges.top + reserve)
        } else {
            TouchRect(width - edges.right - reserve, 0f, width, edges.top + reserve)
        }
    }

    /** A part's size at full scale in this window. */
    fun natural(part: TouchPart): TouchSize {
        val t = tokens
        val k = if (large) t.largeScale else 1f
        return when (part) {
            TouchPart.LeftStick -> (if (large) t.stickZoneLarge else t.stickZone).value.let { TouchSize(it, it) }
            TouchPart.RightStick -> (if (large) t.rightStickLarge else t.rightStick).value.let { TouchSize(it, it) }
            TouchPart.DPad -> TouchSize(t.dpad.value, t.dpad.value) * k
            TouchPart.A, TouchPart.B, TouchPart.X, TouchPart.Y -> TouchSize(t.faceButton.value, t.faceButton.value) * k
            TouchPart.LB, TouchPart.RB, TouchPart.LT, TouchPart.RT -> TouchSize(t.shoulderWidth.value, t.shoulderHeight.value) * k
            TouchPart.Back, TouchPart.Start -> TouchSize(t.menuWidth.value, t.menuHeight.value) * k
            TouchPart.L3, TouchPart.R3 -> TouchSize(t.stickClick.value, t.stickClick.value) * k
        }
    }

    /** The smallest a part gets: a 48 dp target for a button, room for 48 dp directions on a stick or the D-pad. */
    fun minSize(part: TouchPart): TouchSize {
        val minStick = tokens.minStick.value
        return when (part.shape) {
            TouchShape.FloatingStick, TouchShape.FixedStick, TouchShape.DPad -> TouchSize(minStick, minStick)
            TouchShape.Circle, TouchShape.Pill -> natural(part).let { it * (tokens.minTarget.value / min(it.width, it.height)) }
        }
    }

    val defaults: Map<TouchPart, TouchRect> by lazy { defaultRects() }

    /** The safe area's shorter side, which saved sizes are shares of. */
    private val unit: Float get() = min(safe.width, safe.height)

    /** [rect] as a saved placement: its center as shares of [safe], its size as shares of its shorter side. */
    fun placementOf(rect: TouchRect, hidden: Boolean = false) = TouchPlacement(
        x = (rect.centerX - safe.left) / safe.width,
        y = (rect.centerY - safe.top) / safe.height,
        width = rect.width / unit,
        height = rect.height / unit,
        hidden = hidden,
    )

    /** Where [placement] puts [part] in this window, [fit] to it. */
    fun rectOf(part: TouchPart, placement: TouchPlacement): TouchRect = fit(
        part,
        TouchRect.centered(
            safe.left + placement.x * safe.width,
            safe.top + placement.y * safe.height,
            placement.width * unit,
            placement.height * unit,
        ),
    )

    /**
     * [rect] no smaller than [minSize], no larger than [FsTouchControls.maxScale] times its
     * [natural] size or [safe], then moved inside [safe]. Buttons, sticks and the D-pad keep their
     * shape; the left stick's zone can be any rectangle.
     */
    fun fit(part: TouchPart, rect: TouchRect): TouchRect {
        val least = minSize(part)
        val most = natural(part) * tokens.maxScale
        val width: Float
        val height: Float
        if (part == TouchPart.LeftStick) {
            width = rect.width.coerceIn(least.width, max(least.width, min(most.width, safe.width)))
            height = rect.height.coerceIn(least.height, max(least.height, min(most.height, safe.height)))
        } else {
            val shape = natural(part)
            val k = (rect.width / shape.width).takeIf { it.isFinite() && it > 0f } ?: 1f
            val lo = max(least.width / shape.width, least.height / shape.height)
            val hi = minOf(tokens.maxScale, safe.width / shape.width, safe.height / shape.height)
            val scale = k.coerceIn(lo, max(lo, hi))
            width = shape.width * scale
            height = shape.height * scale
        }
        return TouchRect.centered(rect.centerX, rect.centerY, width, height).movedInside(safe)
    }

    /** Every part where [placements] put it (the player's layout for this [bucket]), else where the defaults do. */
    fun layout(placements: Map<TouchPart, TouchPlacement>? = null): TouchLayout = TouchLayout(
        width = width,
        height = height,
        safe = safe,
        pauseCorner = pauseCorner,
        rects = if (placements == null) defaults else defaults.mapValues { (part, rect) -> placements[part]?.let { rectOf(part, it) } ?: rect },
        hidden = placements.orEmpty().filterValues { it.hidden }.keys,
        stickShare = tokens.stickShare,
        minStick = tokens.minStick.value,
        knobShare = tokens.knobShare,
        dpadDeadShare = tokens.dpadDeadShare,
    )

    /** Inside [safe], out of [pauseCorner], at least [minSize], and clear of each other. */
    fun fits(rects: Map<TouchPart, TouchRect>): Boolean {
        val all = rects.entries.toList()
        return all.withIndex().all { (i, entry) ->
            val (part, rect) = entry
            val least = minSize(part)
            safe.contains(rect) &&
                !rect.overlaps(pauseCorner) &&
                rect.width >= least.width - EPSILON &&
                rect.height >= least.height - EPSILON &&
                all.drop(i + 1).none { (other, otherRect) -> partsOverlap(rect, part.round, otherRect, other.round) }
        }
    }

    /**
     * The arrangement for this window's [bucket] at the largest even scale (1 down to the
     * smallest every part allows) that [fits]; in a window too small for any, the first at that
     * smallest scale, where parts may overlap.
     */
    private fun defaultRects(): Map<TouchPart, TouchRect> {
        val floor = TouchPart.entries.maxOf { part ->
            val least = minSize(part)
            val full = natural(part)
            max(least.width / full.width, least.height / full.height)
        }.coerceAtMost(1f)
        val arrangements = when (bucket) {
            TouchBucket.Phone -> listOf(Arrangement.PairInRow, Arrangement.PairLifted)
            TouchBucket.Large -> listOf(Arrangement.DpadAbove, Arrangement.PairInRow, Arrangement.PairLifted)
            TouchBucket.Portrait -> listOf(Arrangement.Stacked)
        }
        var best: Map<TouchPart, TouchRect>? = null
        var bestScale = 0f
        for (arrangement in arrangements) {
            var scale = 1f
            while (scale >= floor - EPSILON && scale > bestScale) {
                val rects = arrange(arrangement, max(scale, floor))
                if (fits(rects)) {
                    best = rects
                    bestScale = scale
                    break
                }
                scale -= SCALE_STEP
            }
            if (bestScale == 1f) break
        }
        return best ?: arrange(arrangements.first(), floor)
    }

    private enum class Arrangement {
        /** Stick, D-pad, Back and Start, right stick, face buttons along the bottom. */
        PairInRow,

        /** As [PairInRow] with Back and Start raised between the stick clicks, for narrower windows. */
        PairLifted,

        /** The D-pad above the stick, for taller windows. */
        DpadAbove,

        /** Two columns with Back and Start above them, for an upright window. */
        Stacked,
    }

    private fun arrange(arrangement: Arrangement, scale: Float): Map<TouchPart, TouchRect> {
        val rects = mutableMapOf<TouchPart, TouchRect>()
        val gap = tokens.gap.value * scale
        val group = tokens.groupGap.value * scale
        val size = { part: TouchPart -> natural(part) * scale }
        val zone = size(TouchPart.LeftStick)
        val zoneMin = minSize(TouchPart.LeftStick).width
        val dpad = size(TouchPart.DPad).width
        val rightStick = size(TouchPart.RightStick).width
        val menu = size(TouchPart.Back)
        val pairWidth = menu.width * 2 + gap
        val left = safe.left
        val bottom = safe.bottom

        val diamond = rects.faceDiamond(safe.right, bottom, size(TouchPart.A).width, gap)
        val stick: TouchRect
        if (arrangement == Arrangement.Stacked) {
            stick = TouchRect.centered(diamond.centerX, diamond.top - group - rightStick / 2f, rightStick)
            rects[TouchPart.RightStick] = stick
            rects.above(TouchPart.R3, stick, size(TouchPart.R3), gap)
            rects.shoulderRow(TouchPart.RT, TouchPart.RB, atLeft = false, safe.right, rects.getValue(TouchPart.R3).top - gap, size(TouchPart.RT), gap)
        } else {
            rects.shoulderRow(TouchPart.RT, TouchPart.RB, atLeft = false, safe.right, diamond.top - gap, size(TouchPart.RT), gap)
            rects.clearOfPause(gap)
            stick = TouchRect(diamond.left - group - rightStick, bottom - rightStick, diamond.left - group, bottom)
            rects[TouchPart.RightStick] = stick
            rects.above(TouchPart.R3, stick, size(TouchPart.R3), gap)
        }

        when (arrangement) {
            Arrangement.PairInRow -> {
                val pair = pairRect(bottom, left + zoneMin + group + dpad + group, stick.left - group, pairWidth, menu.height)
                rects.pair(pair, menu, gap)
                val zoneWidth = min(zone.width, pair.left - group - dpad - group - left).coerceAtLeast(zoneMin)
                val zoneHeight = min(zone.height, safe.height - size(TouchPart.LT).height - gap).coerceAtLeast(zoneMin)
                rects.stickAndDpadInRow(TouchRect(left, bottom - zoneHeight, left + zoneWidth, bottom), scale, group, gap)
            }
            Arrangement.PairLifted -> {
                val zoneWidth = min(zone.width, stick.left - group - dpad - group - left).coerceAtLeast(zoneMin)
                val zoneHeight = min(zone.height, safe.height - size(TouchPart.LT).height - gap).coerceAtLeast(zoneMin)
                rects.stickAndDpadInRow(TouchRect(left, bottom - zoneHeight, left + zoneWidth, bottom), scale, group, gap)
                val lifted = min(rects.getValue(TouchPart.L3).top, rects.getValue(TouchPart.R3).top) - gap
                rects.pair(pairRect(lifted, rects.getValue(TouchPart.DPad).left, stick.right, pairWidth, menu.height), menu, gap)
            }
            Arrangement.DpadAbove -> {
                val pair = pairRect(bottom, left + zoneMin + group, stick.left - group, pairWidth, menu.height)
                rects.pair(pair, menu, gap)
                val zoneWidth = min(zone.width, pair.left - group - left).coerceAtLeast(zoneMin)
                val zoneRect = TouchRect(left, bottom - zone.height, left + zoneWidth, bottom)
                rects[TouchPart.LeftStick] = zoneRect
                val pad = TouchRect(left, zoneRect.top - group - dpad, left + dpad, zoneRect.top - group)
                rects[TouchPart.DPad] = pad
                val click = size(TouchPart.L3)
                rects[TouchPart.L3] = TouchRect(pad.right + gap, pad.bottom - click.height, pad.right + gap + click.width, pad.bottom)
                rects.shoulderRow(TouchPart.LT, TouchPart.LB, atLeft = true, left, pad.top - gap, size(TouchPart.LT), gap)
            }
            Arrangement.Stacked -> {
                val zoneWidth = min(zone.width, diamond.left - group - left).coerceAtLeast(zoneMin)
                val zoneRect = TouchRect(left, bottom - zone.height, left + zoneWidth, bottom)
                rects[TouchPart.LeftStick] = zoneRect
                val pad = TouchRect(left, zoneRect.top - group - dpad, left + dpad, zoneRect.top - group)
                rects[TouchPart.DPad] = pad
                rects.above(TouchPart.L3, pad, size(TouchPart.L3), gap)
                rects.shoulderRow(TouchPart.LT, TouchPart.LB, atLeft = true, left, rects.getValue(TouchPart.L3).top - gap, size(TouchPart.LT), gap)
                val top = min(rects.getValue(TouchPart.LB).top, rects.getValue(TouchPart.RB).top) - group
                rects.pair(pairRect(top, safe.left, safe.right, pairWidth, menu.height), menu, gap)
            }
        }
        return rects
    }

    /** In a short window, RB and RT slide away from the edge, out from under the pause button. */
    private fun MutableMap<TouchPart, TouchRect>.clearOfPause(gap: Float) {
        val rt = getValue(TouchPart.RT)
        if (!rt.overlaps(pauseCorner)) return
        val shift = rt.right - (pauseCorner.left - gap)
        this[TouchPart.RT] = rt.offset(-shift, 0f)
        this[TouchPart.RB] = getValue(TouchPart.RB).offset(-shift, 0f)
    }

    /** Back and Start's bounds, bottom at [bottom], centered in the window where [from] to [to] allows. */
    private fun pairRect(bottom: Float, from: Float, to: Float, width: Float, height: Float): TouchRect {
        val half = width / 2f
        val center = safe.centerX.coerceIn(from + half, max(from + half, to - half))
        return TouchRect(center - half, bottom - height, center + half, bottom)
    }

    private fun MutableMap<TouchPart, TouchRect>.pair(bounds: TouchRect, menu: TouchSize, gap: Float) {
        this[TouchPart.Back] = TouchRect(bounds.left, bounds.top, bounds.left + menu.width, bounds.bottom)
        this[TouchPart.Start] = TouchRect(bounds.left + menu.width + gap, bounds.top, bounds.right, bounds.bottom)
    }

    /** The stick's [zone], the D-pad beside it at the bottom with L3 above, and LT and LB above the zone. */
    private fun MutableMap<TouchPart, TouchRect>.stickAndDpadInRow(zone: TouchRect, scale: Float, group: Float, gap: Float) {
        this[TouchPart.LeftStick] = zone
        val dpad = natural(TouchPart.DPad).width * scale
        val pad = TouchRect(zone.right + group, zone.bottom - dpad, zone.right + group + dpad, zone.bottom)
        this[TouchPart.DPad] = pad
        above(TouchPart.L3, pad, natural(TouchPart.L3) * scale, gap)
        shoulderRow(TouchPart.LT, TouchPart.LB, atLeft = true, zone.left, zone.top - gap, natural(TouchPart.LT) * scale, gap)
    }

    private companion object {
        const val SCALE_STEP = 0.01f
        const val EPSILON = 0.01f
        val SQRT2 = sqrt(2f)

        /** A, B, X and Y as a diamond in the corner at [right], [bottom], [gap] apart on the diagonals; its bounds. */
        fun MutableMap<TouchPart, TouchRect>.faceDiamond(right: Float, bottom: Float, face: Float, gap: Float): TouchRect {
            val d = (face + gap) / SQRT2
            val cx = right - d - face / 2f
            val cy = bottom - d - face / 2f
            this[TouchPart.A] = TouchRect.centered(cx, cy + d, face)
            this[TouchPart.Y] = TouchRect.centered(cx, cy - d, face)
            this[TouchPart.X] = TouchRect.centered(cx - d, cy, face)
            this[TouchPart.B] = TouchRect.centered(cx + d, cy, face)
            return TouchRect(cx - d - face / 2f, cy - d - face / 2f, right, bottom)
        }

        /** Two shoulder buttons side by side, [outer] at the edge [edgeX], bottoms at [bottom]. */
        fun MutableMap<TouchPart, TouchRect>.shoulderRow(
            outer: TouchPart,
            inner: TouchPart,
            atLeft: Boolean,
            edgeX: Float,
            bottom: Float,
            size: TouchSize,
            gap: Float,
        ) {
            val top = bottom - size.height
            if (atLeft) {
                this[outer] = TouchRect(edgeX, top, edgeX + size.width, bottom)
                this[inner] = TouchRect(edgeX + size.width + gap, top, edgeX + size.width * 2 + gap, bottom)
            } else {
                this[outer] = TouchRect(edgeX - size.width, top, edgeX, bottom)
                this[inner] = TouchRect(edgeX - size.width * 2 - gap, top, edgeX - size.width - gap, bottom)
            }
        }

        fun MutableMap<TouchPart, TouchRect>.above(part: TouchPart, over: TouchRect, size: TouchSize, gap: Float) {
            this[part] = TouchRect.centered(over.centerX, over.top - gap - size.height / 2f, size.width, size.height)
        }
    }
}

/**
 * Where each part is in the window, in dp, and which are [hidden]. The left stick's rect is its
 * zone: a touch there brings the stick, whose base (the zone's shorter side by [stickShare], but
 * at least [minStick] where the zone allows) waits in the zone's bottom left until then.
 */
@Immutable
data class TouchLayout(
    val width: Float,
    val height: Float,
    val safe: TouchRect,
    val pauseCorner: TouchRect,
    val rects: Map<TouchPart, TouchRect>,
    val hidden: Set<TouchPart> = emptySet(),
    val stickShare: Float,
    val minStick: Float,
    val knobShare: Float,
    val dpadDeadShare: Float,
) {
    val shown: Map<TouchPart, TouchRect> get() = rects.filterKeys { it !in hidden }

    fun rect(part: TouchPart): TouchRect = rects.getValue(part)

    /** The side of a stick's base: the left one's from its zone, the right one's is its whole rect. */
    fun stickBase(part: TouchPart): Float {
        val rect = rect(part)
        val side = min(rect.width, rect.height)
        return if (part == TouchPart.LeftStick) (side * stickShare).coerceIn(min(minStick, side), side) else side
    }

    fun stickKnob(part: TouchPart): Float = stickBase(part) * knobShare

    /** The left stick's base before a touch: in its zone's bottom left corner. */
    val stickRest: TouchRect
        get() {
            val zone = rect(TouchPart.LeftStick)
            val base = stickBase(TouchPart.LeftStick)
            return TouchRect(zone.left, zone.bottom - base, zone.left + base, zone.bottom)
        }

    /** Shown parts that overlap another shown part or the pause button's corner. */
    fun conflicts(): Set<TouchPart> {
        val parts = shown.entries.toList()
        return parts.filter { (part, rect) ->
            rect.overlaps(pauseCorner) || parts.any { (other, otherRect) -> other != part && partsOverlap(rect, part.round, otherRect, other.round) }
        }.mapTo(mutableSetOf()) { it.key }
    }
}
