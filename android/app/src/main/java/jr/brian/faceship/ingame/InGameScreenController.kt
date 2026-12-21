package jr.brian.faceship.ingame

import android.app.Activity
import android.hardware.display.DisplayManager
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.WindowManager
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.dual.DisplayTopologyTracker
import jr.brian.faceship.dual.ScreenLayout
import jr.brian.faceship.mods.FrontModRepository
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * The bottom screen while the game runs, for SDL's activity (a plain Activity, Java, outside
 * Hilt): [start] and [stop] from its onStart and onStop, [release] from onDestroy. One screen:
 * nothing is shown. A bottom display that goes mid-game takes the screen with it, and one that
 * comes back gets it again. [onQuit] runs once, when the player confirms Quit to mods.
 *
 * Main thread only.
 */
class InGameScreenController(
    private val activity: Activity,
    noMods: Boolean,
    private val onQuit: Runnable,
) : DisplayManager.DisplayListener {

    private val displays = activity.getSystemService(DisplayManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val scope = MainScope()
    private val tracker = DisplayTopologyTracker {
        // Presentation displays only: a private virtual display (a screen recorder) refuses one.
        displays.getDisplays(DisplayManager.DISPLAY_CATEGORY_PRESENTATION).map { it.displayId }
    }
    private val mutableState = MutableStateFlow(InGameUiState())

    val state: StateFlow<InGameUiState> = mutableState.asStateFlow()

    private var started = false
    private var presentation: InGamePresentation? = null

    init {
        scope.launch { mutableState.update { it.copy(mods = loadMods(noMods)) } }
    }

    fun onIntent(intent: InGameIntent) {
        val before = mutableState.value
        val after = before.reduce(intent)
        mutableState.value = after
        if (after.quitting && !before.quitting) onQuit.run()
    }

    fun start() {
        started = true
        displays.registerDisplayListener(this, main)
        tracker.refresh()
        apply()
    }

    fun stop() {
        started = false
        displays.unregisterDisplayListener(this)
        dismiss()
    }

    fun release() {
        stop()
        scope.cancel()
    }

    override fun onDisplayAdded(displayId: Int) = onDisplaysChanged()

    override fun onDisplayRemoved(displayId: Int) = onDisplaysChanged()

    override fun onDisplayChanged(displayId: Int) = Unit

    private fun onDisplaysChanged() {
        if (tracker.refresh()) apply()
    }

    private suspend fun loadMods(noMods: Boolean): ActiveMods {
        // A no-mods run never needs the mods bridge's library in the game's process.
        if (noMods) return ActiveMods.None
        val repository = FrontModRepository(activity.applicationContext)
        return ActiveMods.resolve(noMods = false, repository.enabledMods(), repository.listMods().map { mods -> mods.map { it.name } })
    }

    private fun apply() {
        val layout = tracker.layout
        if (layout is ScreenLayout.Dual && layout.bottomDisplayId == presentation?.display?.displayId) return
        dismiss()
        if (started && layout is ScreenLayout.Dual && !activity.isFinishing) show(layout.bottomDisplayId)
    }

    private fun show(displayId: Int) {
        val display = displays.getDisplay(displayId) ?: return
        val next = InGamePresentation(activity, display) {
            FsTheme {
                val current by state.collectAsStateWithLifecycle()
                InGameScreen(state = current, onIntent = ::onIntent)
            }
        }
        // The system cancels a presentation when its display goes or changes size: show a fresh
        // one on whatever bottom display there is then.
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
        const val TAG = "InGameScreen"
    }
}
