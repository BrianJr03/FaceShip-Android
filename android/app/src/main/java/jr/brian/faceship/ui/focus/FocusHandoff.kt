package jr.brian.faceship.ui.focus

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue

/**
 * Notices a focused control leaving: focus lost while [layout] differs from when it was gained.
 * [layout] is set during composition, which runs before the removed control lets focus go.
 */
@Stable
internal class FocusHandoff {
    var layout: Any? = null
    private var heldIn: Any? = null
    var dropped by mutableIntStateOf(0)
        private set

    /** A frame after [layout] changed: focus that stayed now belongs to the new layout. */
    fun settle() {
        if (heldIn != null) heldIn = layout
    }

    fun onFocusChanged(hasFocus: Boolean) {
        if (hasFocus) {
            if (heldIn == null) heldIn = layout
            return
        }
        if (heldIn != null && heldIn != layout) dropped++
        heldIn = null
    }
}
