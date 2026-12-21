package jr.brian.faceship.ingame

import android.app.Activity
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.dual.BottomScreenController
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
) {

    private val scope = MainScope()
    private val mutableState = MutableStateFlow(InGameUiState())

    val state: StateFlow<InGameUiState> = mutableState.asStateFlow()

    private val bottomScreen = BottomScreenController(activity) { display ->
        InGamePresentation(activity, display) {
            FsTheme {
                val current by state.collectAsStateWithLifecycle()
                InGameScreen(state = current, onIntent = ::onIntent)
            }
        }
    }

    init {
        scope.launch { mutableState.update { it.copy(mods = loadMods(noMods)) } }
    }

    fun onIntent(intent: InGameIntent) {
        val before = mutableState.value
        val after = before.reduce(intent)
        mutableState.value = after
        if (after.quitting && !before.quitting) onQuit.run()
    }

    fun start() = bottomScreen.start()

    fun stop() = bottomScreen.stop()

    fun release() {
        stop()
        scope.cancel()
    }

    private suspend fun loadMods(noMods: Boolean): ActiveMods {
        // A no-mods run never needs the mods bridge's library in the game's process.
        if (noMods) return ActiveMods.None
        val repository = FrontModRepository(activity.applicationContext)
        return ActiveMods.resolve(noMods = false, repository.enabledMods(), repository.listMods().map { mods -> mods.map { it.name } })
    }
}
