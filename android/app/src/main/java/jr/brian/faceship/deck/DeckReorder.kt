package jr.brian.faceship.deck

import androidx.compose.runtime.Immutable
import jr.brian.faceship.home.moved
import kotlin.math.roundToInt

/** A mod being dragged by its handle on the deck: from load order index [from], [offset] px down so far. */
@Immutable
data class DeckDrag(val name: String, val from: Int, val offset: Float = 0f) {

    /** Where the mod lands if let go now, among [count] mods that are on, rows [step] px apart. */
    fun target(step: Float, count: Int): Int {
        if (step <= 0f || count <= 0) return from
        return (from + (offset / step).roundToInt()).coerceIn(0, count - 1)
    }

    /** How far the dragged row draws from the slot it holds in [preview], so it stays under the finger. */
    fun slack(step: Float, count: Int): Float = offset - (target(step, count) - from) * step

    /** The on mods as they would load if let go now. */
    fun <T> preview(on: List<T>, step: Float): List<T> = on.moved(from, target(step, on.size))
}
