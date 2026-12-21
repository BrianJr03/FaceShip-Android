package jr.brian.faceship.dual

import android.app.Activity
import android.app.Presentation
import android.hardware.display.DisplayManager
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.Display
import android.view.WindowManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner

/**
 * Shows the [presentation] made for the bottom display while [activity] is started and a bottom
 * display exists, following displays as they are added or removed. Stopping the activity (the
 * game starting, the file picker, Home) takes the bottom screen down; starting it again brings it
 * back. One screen: nothing is shown.
 *
 * A lifecycle observer for a ComponentActivity (Home); a plain Activity (SDL's, in the :game
 * process) calls [start] and [stop] from its onStart and onStop instead.
 *
 * [onShowingChanged] hears every change of [showing]. [onSecondDisplayChanged] hears whether a
 * bottom display exists, turned off or not, on each [start] and as displays change while started.
 * Main thread only.
 */
class BottomScreenController(
    private val activity: Activity,
    private val onShowingChanged: (Boolean) -> Unit = {},
    private val onSecondDisplayChanged: (Boolean) -> Unit = {},
    private val presentation: (Display) -> Presentation,
) : DefaultLifecycleObserver, DisplayManager.DisplayListener {

    private val displays = activity.getSystemService(DisplayManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val tracker = DisplayTopologyTracker {
        // Presentation displays only: a private virtual display (a screen recorder) refuses one.
        displays.getDisplays(DisplayManager.DISPLAY_CATEGORY_PRESENTATION).map { it.displayId }
    }

    private var started = false
    private var shown: Presentation? by mutableStateOf(null)

    /** True while the bottom screen is up (two screens and the activity started). Compose state. */
    val showing: Boolean
        get() = shown != null

    /**
     * False keeps the bottom screen off even with a second display, so the app lays out for one
     * screen (the "Use the second screen" setting, or the debug single_screen extra).
     */
    var enabled: Boolean = true
        set(value) {
            if (field == value) return
            field = value
            apply()
        }

    fun start() {
        started = true
        displays.registerDisplayListener(this, main)
        tracker.refresh()
        onSecondDisplayChanged(tracker.layout is ScreenLayout.Dual)
        apply()
    }

    fun stop() {
        started = false
        displays.unregisterDisplayListener(this)
        dismiss()
    }

    override fun onStart(owner: LifecycleOwner) = start()

    override fun onStop(owner: LifecycleOwner) = stop()

    override fun onDisplayAdded(displayId: Int) = onDisplaysChanged()

    override fun onDisplayRemoved(displayId: Int) = onDisplaysChanged()

    override fun onDisplayChanged(displayId: Int) = Unit

    private fun onDisplaysChanged() {
        if (!tracker.refresh()) return
        onSecondDisplayChanged(tracker.layout is ScreenLayout.Dual)
        apply()
    }

    private fun apply() {
        val layout = tracker.layout.usedWhen(enabled)
        if (layout is ScreenLayout.Dual && layout.bottomDisplayId == shown?.display?.displayId) return
        dismiss()
        if (started && layout is ScreenLayout.Dual && !activity.isFinishing) show(layout.bottomDisplayId)
    }

    private fun show(displayId: Int) {
        val display = displays.getDisplay(displayId) ?: return
        val next = presentation(display)
        // The system cancels a presentation when its display goes or changes size (rotation):
        // show a fresh one on whatever bottom display there is then.
        next.setOnDismissListener {
            if (shown === next) {
                shown = null
                onShowingChanged(false)
                main.post { if (started) apply() }
            }
        }
        try {
            next.show()
            shown = next
            onShowingChanged(true)
        } catch (e: WindowManager.InvalidDisplayException) {
            Log.w(TAG, "bottom display $displayId refused the presentation; single screen", e)
        }
    }

    private fun dismiss() {
        val current = shown ?: return
        shown = null
        onShowingChanged(false)
        current.dismiss()
    }

    private companion object {
        const val TAG = "BottomScreen"
    }
}
