package jr.brian.faceship.dual

import android.hardware.display.DisplayManager
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.compose.runtime.Composable
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner

/**
 * Shows [content] on the bottom display while [activity] is started and a bottom display exists,
 * following displays as they are added or removed. Stopping the activity (the game starting, the
 * file picker, Home) takes the bottom screen down; starting it again brings it back.
 *
 * Main thread only.
 */
class BottomScreenController(
    private val activity: ComponentActivity,
    private val content: @Composable () -> Unit,
) : DefaultLifecycleObserver, DisplayManager.DisplayListener {

    private val displays = activity.getSystemService(DisplayManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val tracker = DisplayTopologyTracker {
        // Presentation displays only: a private virtual display (a screen recorder) refuses one.
        displays.getDisplays(DisplayManager.DISPLAY_CATEGORY_PRESENTATION).map { it.displayId }
    }

    private var started = false
    private var presentation: BottomScreenPresentation? = null

    override fun onStart(owner: LifecycleOwner) {
        started = true
        displays.registerDisplayListener(this, main)
        tracker.refresh()
        apply()
    }

    override fun onStop(owner: LifecycleOwner) {
        started = false
        displays.unregisterDisplayListener(this)
        dismiss()
    }

    override fun onDisplayAdded(displayId: Int) = onDisplaysChanged()

    override fun onDisplayRemoved(displayId: Int) = onDisplaysChanged()

    override fun onDisplayChanged(displayId: Int) = Unit

    private fun onDisplaysChanged() {
        if (tracker.refresh()) apply()
    }

    private fun apply() {
        val layout = tracker.layout
        val shownOn = presentation?.display?.displayId
        if (layout is ScreenLayout.Dual && layout.bottomDisplayId == shownOn) return
        dismiss()
        if (started && layout is ScreenLayout.Dual) show(layout.bottomDisplayId)
    }

    private fun show(displayId: Int) {
        val display = displays.getDisplay(displayId) ?: return
        val next = BottomScreenPresentation(activity, display, content)
        // The system cancels a presentation when its display goes or changes size (rotation):
        // show a fresh one on whatever bottom display there is then.
        next.setOnDismissListener {
            if (presentation === next) {
                presentation = null
                main.post { if (started) apply() }
            }
        }
        try {
            next.show()
            presentation = next
        } catch (e: WindowManager.InvalidDisplayException) {
            Log.w(TAG, "bottom display $displayId refused the presentation; single screen", e)
        }
    }

    private fun dismiss() {
        val shown = presentation ?: return
        presentation = null
        shown.dismiss()
    }

    private companion object {
        const val TAG = "BottomScreen"
    }
}
