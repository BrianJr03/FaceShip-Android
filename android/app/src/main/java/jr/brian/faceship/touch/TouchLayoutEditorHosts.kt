package jr.brian.faceship.touch

import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.view.ViewGroup
import androidx.activity.ComponentActivity
import androidx.activity.ComponentDialog
import androidx.activity.addCallback
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.core.graphics.drawable.toDrawable
import androidx.lifecycle.lifecycleScope
import jr.brian.faceship.R
import jr.brian.faceship.settings.ScreenSetting
import jr.brian.faceship.settings.ThemeSetting
import jr.brian.faceship.ui.system.LocalAvoidCutout
import jr.brian.faceship.ui.system.fullScreenWithoutBars
import jr.brian.faceship.ui.system.keepSystemBarsHidden
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** One editing of the layouts, from what was saved; the state lives outside composition so Back can finish it. */
class TouchEditorSession(saved: TouchLayouts) {
    var state: TouchEditorState by mutableStateOf(TouchEditorState(saved))
        private set

    fun onIntent(intent: TouchEditorIntent, frame: TouchFrame) {
        state = state.reduce(intent, frame)
    }
}

/** The editor for [session] in the player's theme, the controls laid out left to right whatever the language. */
@Composable
fun TouchLayoutEditorHost(session: TouchEditorSession, onDone: () -> Unit, modifier: Modifier = Modifier) {
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        TouchLayoutEditor(state = session.state, onIntent = session::onIntent, onDone = onDone, modifier = modifier)
    }
}

/**
 * Settings' Edit layout: the editor full screen and landscape, as the game is, so it gets the
 * game's window shape (folding or unfolding mid-edit switches to that shape's layout and keeps
 * both edits). Done and Back save and close.
 */
class TouchLayoutEditorActivity : ComponentActivity() {

    private var session: TouchEditorSession? = null
    private var finishing = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        keepSystemBarsHidden()
        onBackPressedDispatcher.addCallback(this) { saveAndFinish() }
        val store = TouchLayoutStore.of(this)
        val theme = ThemeSetting.theme(this)
        val avoidCutout = ScreenSetting.avoidCutout(this)
        lifecycleScope.launch {
            val opened = TouchEditorSession(withContext(Dispatchers.IO) { store.load() })
            session = opened
            setContent {
                FsTheme(theme = theme, animateStars = false, starPointer = false) {
                    CompositionLocalProvider(LocalAvoidCutout provides avoidCutout) {
                        TouchLayoutEditorHost(session = opened, onDone = ::saveAndFinish)
                    }
                }
            }
        }
    }

    private fun saveAndFinish() {
        if (finishing) return
        finishing = true
        val layouts = session?.state?.layouts
        lifecycleScope.launch {
            if (layouts != null) withContext(Dispatchers.IO) { TouchLayoutStore.of(applicationContext).save(layouts) }
            finish()
        }
    }
}

/**
 * The editor over the game, from the pause screen. Like the pause overlay it takes window focus,
 * which keeps the game paused and its input away from the game, and its window is clear so the
 * paused picture shows through the editor's scrim. Back (the callback on Android 14 and later, the
 * key on 13) goes to [onBack].
 */
class TouchLayoutEditorDialog(
    activity: Activity,
    onBack: () -> Unit,
    private val content: @Composable () -> Unit,
) : ComponentDialog(activity, R.style.Theme_FaceShip_Game) {

    init {
        setCancelable(false)
        onBackPressedDispatcher.addCallback(this) { onBack() }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val window = checkNotNull(window)
        window.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        window.setBackgroundDrawable(Color.TRANSPARENT.toDrawable())
        fullScreenWithoutBars()
        setContentView(ComposeView(context).apply { setContent(content) })
    }
}
