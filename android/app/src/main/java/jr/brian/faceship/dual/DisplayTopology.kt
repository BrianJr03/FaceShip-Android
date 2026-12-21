package jr.brian.faceship.dual

import android.view.Display

/** The screens the home screen has right now. */
sealed interface ScreenLayout {
    data object Single : ScreenLayout

    /** The home screen on the top display and the bottom screen on [bottomDisplayId]. */
    data class Dual(val bottomDisplayId: Int) : ScreenLayout
}

/** What to lay out for: this layout, or [ScreenLayout.Single] while the bottom screen is turned off. */
fun ScreenLayout.usedWhen(enabled: Boolean): ScreenLayout = if (enabled) this else ScreenLayout.Single

/**
 * Resolves the Thor's two displays as Command Panel does: top is always the default display (0),
 * the bottom is the first other display (4 on the Thor). Anything else is a single screen.
 */
object DisplayTopology {
    const val TOP_DISPLAY_ID = Display.DEFAULT_DISPLAY

    fun layoutOf(displayIds: List<Int>): ScreenLayout =
        displayIds.firstOrNull { it != TOP_DISPLAY_ID }?.let(ScreenLayout::Dual) ?: ScreenLayout.Single
}

/**
 * Follows displays as they come and go. [refresh] on every display callback; it says whether the
 * layout changed, so a bottom display that goes away falls back to one screen and one that comes
 * back gets the bottom screen again.
 */
class DisplayTopologyTracker(private val displayIds: () -> List<Int>) {

    var layout: ScreenLayout = DisplayTopology.layoutOf(displayIds())
        private set

    fun refresh(): Boolean {
        val next = DisplayTopology.layoutOf(displayIds())
        if (next == layout) return false
        layout = next
        return true
    }
}
