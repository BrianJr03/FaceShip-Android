package jr.brian.faceship.ingame

import android.app.Activity
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.io.File
import jr.brian.faceship.BuildConfig
import jr.brian.faceship.dual.BottomScreenController
import jr.brian.faceship.mods.FrontModRepository
import jr.brian.faceship.settings.PrefsSettingsRepository
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val TICK_MS = 1000L
private const val SETTINGS_DIR = "sb4-recomp"
private const val CRASHES_DIR = "crashes"
private const val LOG_FILE = "game.log"
private const val TAG = "FaceShip"

/**
 * The bottom screen while the game runs, for SDL's activity (a plain Activity, Java, outside
 * Hilt): [start] and [stop] from its onStart and onStop, [release] from onDestroy. One screen:
 * nothing is shown. A bottom display that goes mid-game takes the screen with it, and one that
 * comes back gets it again. [onQuit] runs once, when the player confirms Quit to mods. Time
 * played counts while the activity is started.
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
    private val clock = PlayClock(SystemClock::elapsedRealtime)
    private var ticking: Job? = null

    /** The game's process has its own copy of the settings, read once; they can't change mid-run. */
    private val animateStars = MutableStateFlow(false)

    val state: StateFlow<InGameUiState> = mutableState.asStateFlow()

    private val bottomScreen = BottomScreenController(activity) { display ->
        InGamePresentation(activity, display) {
            val stars by animateStars.collectAsStateWithLifecycle()
            FsTheme(animateStars = stars) {
                val current by state.collectAsStateWithLifecycle()
                InGameScreen(state = current, onIntent = ::onIntent)
            }
        }
    }

    init {
        scope.launch { mutableState.update { it.copy(mods = loadMods(noMods)) } }
        scope.launch {
            PrefsSettingsRepository(activity.applicationContext).settings.collect { animateStars.value = it.animateStars }
        }
    }

    fun onIntent(intent: InGameIntent) {
        val before = mutableState.value
        val after = before.reduce(intent)
        mutableState.value = after
        if (after.quitting && !before.quitting) onQuit.run()
        val problem = (after.panel as? InGamePanel.Report)?.problem
        if (problem != null && startsSaving(before, after)) saveReport(problem)
    }

    fun start() {
        clock.resume()
        ticking?.cancel()
        ticking = scope.launch {
            while (isActive) {
                mutableState.update { it.copy(playedMillis = clock.elapsedMillis()) }
                delay(TICK_MS)
            }
        }
        bottomScreen.start()
    }

    fun stop() {
        bottomScreen.stop()
        ticking?.cancel()
        ticking = null
        clock.pause()
    }

    fun release() {
        stop()
        scope.cancel()
    }

    private fun saveReport(problem: ProblemKind) {
        val current = mutableState.value
        val report = ProblemReport(
            problem = problem,
            playedMillis = clock.elapsedMillis(),
            mods = current.mods,
            appVersion = BuildConfig.VERSION_NAME,
        )
        val home = activity.getExternalFilesDir(null) ?: activity.filesDir
        val writer = ProblemReportWriter(
            dir = File(File(home, SETTINGS_DIR), CRASHES_DIR),
            log = File(home, LOG_FILE),
        )
        scope.launch {
            val written = withContext(Dispatchers.IO) { writer.write(report) }
            written.exceptionOrNull()?.let { Log.w(TAG, "problem report not saved", it) }
            onIntent(InGameIntent.ReportWritten(written.getOrNull()))
        }
    }

    private suspend fun loadMods(noMods: Boolean): ActiveMods {
        // A no-mods run never needs the mods bridge's library in the game's process.
        if (noMods) return ActiveMods.None
        val repository = FrontModRepository(activity.applicationContext)
        return ActiveMods.resolve(noMods = false, repository.enabledMods(), repository.listMods().map { mods -> mods.map { it.name } })
    }
}
