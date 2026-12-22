package jr.brian.faceship.touch

import android.annotation.SuppressLint
import android.app.Activity
import android.hardware.input.InputManager
import android.view.Gravity
import android.view.InputDevice
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.widget.FrameLayout
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import jr.brian.faceship.BuildConfig
import jr.brian.faceship.R
import jr.brian.faceship.ingame.InGameUiState
import jr.brian.faceship.ingame.PresentationOwner
import jr.brian.faceship.settings.ScreenSetting
import jr.brian.faceship.settings.ThemeSetting
import jr.brian.faceship.ui.system.LocalAvoidCutout
import jr.brian.faceship.ui.system.fsSafeDrawing
import jr.brian.faceship.ui.theme.FsTheme
import jr.brian.faceship.ui.theme.FsTouchControls
import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The game window's content area and what its edges keep clear, in dp. */
private data class TouchWindow(val width: Float, val height: Float, val edges: TouchEdges, val pauseAtLeft: Boolean)

/**
 * The on-screen touch controls over the game, for SDL's activity (a plain Activity, Java,
 * outside Hilt): [stop] from its onStop, [release] from onDestroy. Each part of the pad is its
 * own view over SDL's, exactly as big as the part, so touches elsewhere reach the game (a tap on
 * the picture aims the Star Pointer and shoots, even while a thumb holds the stick) and a finger
 * on one part never takes another's. They never take focus (that would pause the game) and are
 * hidden from accessibility. [TouchControlsState] has the rules for showing them and attaching
 * the virtual pad; a real gamepad's input and touches are seen through the window's callback,
 * which passes everything on unchanged. Main thread only.
 */
class TouchControlsController(
    private val activity: Activity,
    inGame: StateFlow<InGameUiState>,
) {
    private val mode = TouchControlsSetting.mode(activity)
    private val opacity = TouchControlsSetting.opacity(activity)
    private val theme = ThemeSetting.theme(activity)
    private val avoidCutout = ScreenSetting.avoidCutout(activity)

    // The theme's touch tokens are these defaults everywhere; the views' layout is set outside composition.
    private val tokens = FsTouchControls()
    private val scope = MainScope()
    private val pad: TouchPad = if (BuildConfig.DEV_EXTRAS) LoggingTouchPad(SdlTouchPad) else SdlTouchPad
    private val input = TouchControlsInput(pad)
    private val state = MutableStateFlow(TouchControlsState(mode, realPadConnected = anyRealGamepad()))
    private val gameWindow = MutableStateFlow<TouchWindow?>(null)
    private val hintDismissed = MutableStateFlow(TouchControlsSetting.hintSeen(activity))
    private val owner = PresentationOwner()
    private var watcher: InputWatcher? = null
    private val inputManager = activity.getSystemService(InputManager::class.java)
    private val views = mutableMapOf<TouchPart, ComposeView>()
    private val store = TouchLayoutStore.of(activity)
    private val saved = MutableStateFlow(TouchLayouts())
    private var editor: TouchLayoutEditorDialog? = null
    private var editing: TouchEditorSession? = null

    // android.R: the app's own R is imported.
    private val content: ViewGroup = activity.findViewById(android.R.id.content)

    private val visible = state.map { it.visible }.distinctUntilChanged()
    private val hintShowing = combine(visible, hintDismissed) { shown, dismissed -> shown && !dismissed }

    private val layout: StateFlow<TouchLayout?> = combine(gameWindow, saved) { window, layouts ->
        window?.let { w -> TouchFrame(w.width, w.height, w.edges, tokens, w.pauseAtLeft).let { it.layout(layouts[it.bucket]) } }
    }.stateIn(scope, SharingStarted.Eagerly, null)

    /** Whether the pause screen offers the layout editor: the controls are in use this run. */
    val editable: StateFlow<Boolean> = state
        .map { mode != TouchControlsMode.Off && it.attach == TouchControlsState.PadAttach.Attached }
        .stateIn(scope, SharingStarted.Eagerly, false)

    private val devices = object : InputManager.InputDeviceListener {
        override fun onInputDeviceAdded(deviceId: Int) = padsChanged()
        override fun onInputDeviceRemoved(deviceId: Int) = padsChanged()
        override fun onInputDeviceChanged(deviceId: Int) = padsChanged()
    }

    private val sizeWatcher = View.OnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> measureWindow() }

    private val focusWatcher = ViewTreeObserver.OnWindowFocusChangeListener { hasFocus ->
        if (!hasFocus) input.releaseAll()
    }

    init {
        if (mode != TouchControlsMode.Off) start(inGame)
    }

    private fun start(inGame: StateFlow<InGameUiState>) {
        scope.launch { saved.value = withContext(Dispatchers.IO) { store.load() } }
        TouchPart.entries.forEach(::addPartView)
        addHint()
        content.addOnLayoutChangeListener(sizeWatcher)
        content.viewTreeObserver.addOnWindowFocusChangeListener(focusWatcher)
        measureWindow()
        inputManager?.registerInputDeviceListener(devices, null)
        val window = activity.window
        watcher = InputWatcher(window.callback, ::onEvent).also { window.callback = it }
        scope.launch {
            inGame.map { it.paused || it.quitting }.distinctUntilChanged().collect { onEvent(TouchControlsEvent.Paused(it)) }
        }
        scope.launch {
            state.collect { current ->
                if (current.shouldAttach) attach()
                if (!current.visible) input.releaseAll()
            }
        }
        scope.launch { layout.collect { it?.let(::placeViews) } }
    }

    /** The game is leaving the screen: nothing stays held. */
    fun stop() {
        input.releaseAll()
    }

    /**
     * Opens the layout editor over the game (from the pause screen, before it closes, so the game
     * stays paused). Done or Back saves the layouts and the controls take them at once.
     */
    fun editLayout() {
        if (editor != null || activity.isFinishing) return
        val session = TouchEditorSession(saved.value)
        editing = session
        editor = TouchLayoutEditorDialog(activity, onBack = ::finishEditing) {
            OverlayTheme { TouchLayoutEditorHost(session = session, onDone = ::finishEditing) }
        }.also { it.show() }
    }

    private fun finishEditing() {
        val layouts = editing?.state?.layouts ?: return
        saved.value = layouts
        scope.launch(Dispatchers.IO) { store.save(layouts) }
        editor?.dismiss()
        editor = null
        editing = null
    }

    /** The game is ending; the pad goes with its process. */
    fun release() {
        editor?.dismiss()
        editor = null
        input.releaseAll()
        scope.cancel()
        inputManager?.unregisterInputDeviceListener(devices)
        content.removeOnLayoutChangeListener(sizeWatcher)
        content.viewTreeObserver.takeIf { it.isAlive }?.removeOnWindowFocusChangeListener(focusWatcher)
        watcher?.let { if (activity.window.callback === it) activity.window.callback = it.wrapped }
        watcher = null
        owner.destroy()
    }

    private fun onEvent(event: TouchControlsEvent) {
        state.update { it.reduce(event) }
    }

    private fun attach() {
        onEvent(TouchControlsEvent.AttachStarted)
        scope.launch {
            val attached = withContext(Dispatchers.Default) { attachWhenReady(pad) }
            onEvent(if (attached) TouchControlsEvent.Attached else TouchControlsEvent.AttachFailed)
        }
    }

    private fun padsChanged() {
        onEvent(TouchControlsEvent.RealPadsChanged(anyRealGamepad()))
    }

    private fun anyRealGamepad(): Boolean = InputDevice.getDeviceIds().any { id ->
        InputDevice.getDevice(id)?.let { isRealGamepad(it.sources, it.isVirtual) } == true
    }

    private fun measureWindow() {
        val density = activity.resources.displayMetrics.density
        val width = content.width - content.paddingLeft - content.paddingRight
        val height = content.height - content.paddingTop - content.paddingBottom
        if (width <= 0 || height <= 0) return
        val edges = ViewCompat.getRootWindowInsets(content)?.let { touchEdges(it, content, density) } ?: TouchEdges()
        gameWindow.value = TouchWindow(width / density, height / density, edges, content.layoutDirection == View.LAYOUT_DIRECTION_RTL)
    }

    /** Each part's view where [layout] puts it (from the content's padded top left), hidden parts gone. */
    private fun placeViews(layout: TouchLayout) {
        val density = activity.resources.displayMetrics.density
        views.forEach { (part, view) ->
            val rect = layout.rect(part)
            val params = view.layoutParams as FrameLayout.LayoutParams
            val left = (rect.left * density).roundToInt()
            val top = (rect.top * density).roundToInt()
            val width = (rect.right * density).roundToInt() - left
            val height = (rect.bottom * density).roundToInt() - top
            if (params.leftMargin != left || params.topMargin != top || params.width != width || params.height != height) {
                params.leftMargin = left
                params.topMargin = top
                params.width = width
                params.height = height
                view.layoutParams = params
            }
            view.visibility = if (part in layout.hidden) View.GONE else View.VISIBLE
        }
    }

    // A game's stick is on the left whatever the language, so the views' gravity is absolute.
    @SuppressLint("RtlHardcoded")
    private fun addPartView(part: TouchPart) {
        val view = addOverlayView(
            id = View.generateViewId(),
            params = FrameLayout.LayoutParams(0, 0, Gravity.TOP or Gravity.LEFT),
            hideFromAccessibility = true,
        ) {
            val shown by visible.collectAsStateWithLifecycle(initialValue = false)
            val current by layout.collectAsStateWithLifecycle()
            val placed = current
            AnimatedVisibility(visible = shown && placed != null, enter = fadeIn(FsTheme.motion.fade()), exit = ExitTransition.None) {
                if (placed != null) TouchPartControl(part = part, layout = placed, input = input, opacity = opacity)
            }
        }
        views[part] = view
    }

    private fun addHint() {
        val params = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.TOP or Gravity.CENTER_HORIZONTAL,
        )
        addOverlayView(R.id.touch_hint, params, hideFromAccessibility = false) {
            val shown by hintShowing.collectAsStateWithLifecycle(initialValue = false)
            AnimatedVisibility(visible = shown, enter = fadeIn(FsTheme.motion.fade()), exit = ExitTransition.None) {
                TouchHint(
                    onDismiss = {
                        hintDismissed.value = true
                        TouchControlsSetting.setHintSeen(activity)
                    },
                    modifier = Modifier
                        .windowInsetsPadding(WindowInsets.fsSafeDrawing)
                        .padding(FsTheme.spacing.lg),
                )
            }
        }
    }

    /** The player's theme for the views over the game, laid out left to right whatever the language. */
    @Composable
    private fun OverlayTheme(body: @Composable () -> Unit) {
        FsTheme(theme = theme, animateStars = false, starPointer = false) {
            CompositionLocalProvider(
                LocalAvoidCutout provides avoidCutout,
                LocalLayoutDirection provides LayoutDirection.Ltr,
                content = body,
            )
        }
    }

    private fun addOverlayView(id: Int, params: FrameLayout.LayoutParams, hideFromAccessibility: Boolean, body: @Composable () -> Unit): ComposeView {
        val view = ComposeView(activity).apply {
            this.id = id
            descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
            isFocusable = false
            if (hideFromAccessibility) importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
            setViewTreeLifecycleOwner(owner)
            setViewTreeViewModelStoreOwner(owner)
            setViewTreeSavedStateRegistryOwner(owner)
            setContent { OverlayTheme(body) }
        }
        owner.resume()
        activity.addContentView(view, params)
        return view
    }
}

/**
 * What [view]'s edges keep clear for the controls, in dp from its padded area: the bars (the
 * cutout too, which the content's padding already takes when "Avoid camera cutout" is on) and the
 * side and bottom gesture zones, so a control never starts a back swipe. The top is the pause
 * button's, which keeps to the bars.
 */
private fun touchEdges(insets: WindowInsetsCompat, view: View, density: Float): TouchEdges {
    val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
    val gestures = insets.getInsets(WindowInsetsCompat.Type.systemGestures())
    fun edge(inset: Int, padding: Int): Float = (inset - padding).coerceAtLeast(0) / density
    return TouchEdges(
        left = edge(max(bars.left, gestures.left), view.paddingLeft),
        top = edge(bars.top, view.paddingTop),
        right = edge(max(bars.right, gestures.right), view.paddingRight),
        bottom = edge(max(bars.bottom, gestures.bottom), view.paddingBottom),
    )
}
