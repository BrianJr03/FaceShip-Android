package jr.brian.faceship.ingame

import android.app.Activity
import android.os.SystemClock
import android.util.Log
import android.view.Gravity
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.ComposeView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import java.io.File
import jr.brian.faceship.BuildConfig
import jr.brian.faceship.R
import jr.brian.faceship.dual.BottomScreenController
import jr.brian.faceship.mods.FrontModRepository
import jr.brian.faceship.settings.PrefsSettingsRepository
import jr.brian.faceship.settings.ScreenSetting
import jr.brian.faceship.settings.ThemeSetting
import jr.brian.faceship.themeart.ThemeArt
import jr.brian.faceship.themeart.readSavedThemeArt
import jr.brian.faceship.themeart.useGameArt
import jr.brian.faceship.ui.system.LocalAvoidCutout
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
private const val PAUSE_HINT_MS = 4000L
private const val SETTINGS_DIR = "sb4-recomp"
private const val CRASHES_DIR = "crashes"
private const val LOG_FILE = "game.log"
private const val TAG = "FaceShip"

/**
 * The bottom screen while the game runs, for SDL's activity (a plain Activity, Java, outside
 * Hilt): [start] and [stop] from its onStart and onStop, [release] from onDestroy. A bottom
 * display that goes mid-game takes the screen with it, and one that comes back gets it again.
 * One screen (none, or [singleScreen] forcing it): a small pause button over the game opens the
 * same run deck as a [PauseOverlay], unless Settings hides it. The system's Back, from either
 * screen, goes to [onSystemBack]. [onQuit] runs once, when the player confirms Quit to mods.
 * Time played counts while the activity is started.
 *
 * The pause button is a touch target rather than a long press of Start: SDL reads the gamepad
 * from the game view's key events, so telling a long press apart would hold back every Start
 * press from the game until it is let go.
 *
 * Main thread only.
 */
class InGameScreenController(
    private val activity: Activity,
    noMods: Boolean,
    singleScreen: Boolean,
    private val onQuit: Runnable,
) {

    private val scope = MainScope()
    private val mutableState = MutableStateFlow(InGameUiState())
    private val clock = PlayClock(SystemClock::elapsedRealtime)
    private var ticking: Job? = null

    /** The game's process has its own copy of the settings, read once; they can't change mid-run. */
    private val animateStars = MutableStateFlow(false)
    private val theme = MutableStateFlow(ThemeSetting.theme(activity))
    private val gameArtOn = MutableStateFlow(ThemeSetting.useGameArt(activity))
    private val starPointer = MutableStateFlow(ThemeSetting.starPointer(activity))
    private val avoidCutout = MutableStateFlow(ScreenSetting.avoidCutout(activity))
    private val showPauseButton = ScreenSetting.showPauseButton(activity)
    private val pauseHint = MutableStateFlow(false)

    /** The Galaxy art as saved; this process never builds it. */
    private val themeArt = MutableStateFlow<ThemeArt?>(null)

    val state: StateFlow<InGameUiState> = mutableState.asStateFlow()

    private val bottomScreen = BottomScreenController(activity) { display ->
        InGamePresentation(activity, display, onBack = ::onSystemBack) {
            InGameTheme {
                val current by state.collectAsStateWithLifecycle()
                InGameScreen(state = current, onIntent = ::onIntent)
            }
        }
    }

    private val pauseButtonOwner = PresentationOwner()
    private var editTouchLayout: Runnable? = null
    private var pauseOverlay: PauseOverlayDialog? = null

    init {
        bottomScreen.enabled = !singleScreen
        addPauseButton()
        if (PauseHintStore(activity.applicationContext).take(showPauseButton)) {
            pauseHint.value = true
            scope.launch {
                delay(PAUSE_HINT_MS)
                pauseHint.value = false
            }
        }
        scope.launch { mutableState.update { it.copy(mods = loadMods(noMods)) } }
        scope.launch {
            PrefsSettingsRepository(activity.applicationContext).settings.collect {
                animateStars.value = it.animateStars
                theme.value = it.theme
                gameArtOn.value = useGameArt(it)
                starPointer.value = it.starPointer
                avoidCutout.value = it.avoidCutout
            }
        }
        scope.launch {
            themeArt.value = withContext(Dispatchers.IO) { readSavedThemeArt(activity.applicationContext) }
        }
    }

    @Composable
    private fun InGameTheme(content: @Composable () -> Unit) {
        val stars by animateStars.collectAsStateWithLifecycle()
        val current by theme.collectAsStateWithLifecycle()
        val artOn by gameArtOn.collectAsStateWithLifecycle()
        val art by themeArt.collectAsStateWithLifecycle()
        val pointer by starPointer.collectAsStateWithLifecycle()
        val keepClear by avoidCutout.collectAsStateWithLifecycle()
        FsTheme(
            theme = current,
            animateStars = stars,
            themeArt = art.takeIf { artOn },
            starPointer = pointer,
        ) {
            CompositionLocalProvider(LocalAvoidCutout provides keepClear, content = content)
        }
    }

    fun onIntent(intent: InGameIntent) {
        val before = mutableState.value
        val after = before.reduce(intent)
        mutableState.value = after
        // The editor opens before the overlay closes, so the game never gets focus back between them.
        if (intent == InGameIntent.EditTouchLayout && before.paused && !after.paused) editTouchLayout?.run()
        showPauseOverlay(after.paused)
        if (after.quitting && !before.quitting) onQuit.run()
        val problem = (after.panel as? InGamePanel.Report)?.problem
        if (problem != null && startsSaving(before, after)) saveReport(problem)
    }

    /**
     * The touch controls' layout editor, offered in the pause overlay while [editable]; [edit]
     * opens it over the game.
     */
    fun attachTouchLayoutEditor(editable: StateFlow<Boolean>, edit: Runnable) {
        editTouchLayout = edit
        scope.launch { editable.collect { on -> mutableState.update { it.copy(touchLayoutEditable = on) } } }
    }

    /** The system's Back from either screen: never ends the game, see [InGameIntent.SystemBack]. */
    fun onSystemBack() = onIntent(InGameIntent.SystemBack)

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
        // The game is leaving the screen; it comes back running, not to a stale overlay.
        mutableState.update { it.copy(paused = false) }
        showPauseOverlay(false)
        bottomScreen.stop()
        ticking?.cancel()
        ticking = null
        clock.pause()
    }

    fun release() {
        stop()
        pauseButtonOwner.destroy()
        scope.cancel()
    }

    /**
     * Over SDL's views, as small as the button so other touches reach the game. It blocks focus
     * for its views, so the game's view keeps the gamepad.
     */
    private fun addPauseButton() {
        val view = ComposeView(activity).apply {
            id = R.id.pause_button
            descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
            isFocusable = false
            setViewTreeLifecycleOwner(pauseButtonOwner)
            setViewTreeViewModelStoreOwner(pauseButtonOwner)
            setViewTreeSavedStateRegistryOwner(pauseButtonOwner)
            setContent {
                InGameTheme {
                    val current by state.collectAsStateWithLifecycle()
                    val hint by pauseHint.collectAsStateWithLifecycle()
                    val playing = !current.paused && !current.quitting
                    if (showPauseButton && !bottomScreen.showing && playing) {
                        PauseButton(onPause = { onIntent(InGameIntent.Pause) })
                    } else {
                        BackPausesHint(visible = hint && playing)
                    }
                }
            }
        }
        pauseButtonOwner.resume()
        activity.addContentView(
            view,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP or Gravity.END,
            ),
        )
    }

    private fun showPauseOverlay(show: Boolean) {
        val shown = pauseOverlay
        when {
            show && shown == null && !activity.isFinishing -> pauseOverlay = PauseOverlayDialog(activity, onBack = ::onSystemBack) {
                InGameTheme {
                    val current by state.collectAsStateWithLifecycle()
                    PauseOverlay(state = current, onIntent = ::onIntent)
                }
            }.also { it.show() }
            !show && shown != null -> {
                pauseOverlay = null
                shown.dismiss()
            }
        }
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
