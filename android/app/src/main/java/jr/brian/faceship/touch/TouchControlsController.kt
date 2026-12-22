package jr.brian.faceship.touch

import android.annotation.SuppressLint
import android.app.Activity
import android.hardware.input.InputManager
import android.view.Gravity
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.view.Window
import android.widget.FrameLayout
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemGestures
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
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
import kotlin.math.abs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The game window's content area, in dp. */
private data class TouchArea(val width: Float, val height: Float)

/**
 * The on-screen touch controls over the game, for SDL's activity (a plain Activity, Java,
 * outside Hilt): [stop] from its onStop, [release] from onDestroy. The stick and the buttons are
 * two views added over SDL's like the pause button, each only as big as its cluster, so touches
 * elsewhere reach the game (a tap on the picture aims the Star Pointer and shoots). They never
 * take focus (that would pause the game) and are hidden from accessibility. [TouchControlsState]
 * has the rules for showing them and attaching the virtual pad; a real gamepad's input and touches
 * are seen through the window's callback, which passes everything on unchanged. Main thread only.
 */
class TouchControlsController(
    private val activity: Activity,
    inGame: StateFlow<InGameUiState>,
) {
    private val mode = TouchControlsSetting.mode(activity)
    private val opacity = TouchControlsSetting.opacity(activity)
    private val scope = MainScope()
    private val pad: TouchPad = if (BuildConfig.DEV_EXTRAS) LoggingTouchPad(SdlTouchPad) else SdlTouchPad
    private val input = TouchControlsInput(pad)
    private val state = MutableStateFlow(TouchControlsState(mode, realPadConnected = anyRealGamepad()))
    private val area = MutableStateFlow<TouchArea?>(null)
    private val hintDismissed = MutableStateFlow(TouchControlsSetting.hintSeen(activity))
    private val owner = PresentationOwner()
    private var watcher: InputWatcher? = null
    private val inputManager = activity.getSystemService(InputManager::class.java)

    // android.R: the app's own R is imported.
    private val content: ViewGroup = activity.findViewById(android.R.id.content)

    private val visible = state.map { it.visible }.distinctUntilChanged()
    private val hintShowing = combine(visible, hintDismissed) { shown, dismissed -> shown && !dismissed }

    private val devices = object : InputManager.InputDeviceListener {
        override fun onInputDeviceAdded(deviceId: Int) = padsChanged()
        override fun onInputDeviceRemoved(deviceId: Int) = padsChanged()
        override fun onInputDeviceChanged(deviceId: Int) = padsChanged()
    }

    private val sizeWatcher = View.OnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> measureArea() }

    private val focusWatcher = ViewTreeObserver.OnWindowFocusChangeListener { hasFocus ->
        if (!hasFocus) input.releaseAll()
    }

    init {
        if (mode != TouchControlsMode.Off) start(inGame)
    }

    // A game's stick is on the left whatever the language, so the clusters' gravity is absolute.
    @SuppressLint("RtlHardcoded")
    private fun start(inGame: StateFlow<InGameUiState>) {
        addCluster(R.id.touch_stick, Gravity.BOTTOM or Gravity.LEFT, hideFromAccessibility = true) { layout ->
            TouchStickCluster(layout = layout, input = input, opacity = opacity)
        }
        addCluster(R.id.touch_buttons, Gravity.BOTTOM or Gravity.RIGHT, hideFromAccessibility = true) { layout ->
            TouchButtonsCluster(layout = layout, input = input, opacity = opacity)
        }
        addHint()
        content.addOnLayoutChangeListener(sizeWatcher)
        content.viewTreeObserver.addOnWindowFocusChangeListener(focusWatcher)
        measureArea()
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
    }

    /** The game is leaving the screen: nothing stays held. */
    fun stop() {
        input.releaseAll()
    }

    /** The game is ending; the pad goes with its process. */
    fun release() {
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

    private fun measureArea() {
        val density = activity.resources.displayMetrics.density
        val width = content.width - content.paddingLeft - content.paddingRight
        val height = content.height - content.paddingTop - content.paddingBottom
        if (width > 0 && height > 0) area.value = TouchArea(width / density, height / density)
    }

    private fun addCluster(id: Int, gravity: Int, hideFromAccessibility: Boolean, cluster: @Composable (TouchLayout) -> Unit) {
        addOverlayView(id, gravity, hideFromAccessibility) {
            val shown by visible.collectAsStateWithLifecycle(initialValue = false)
            val size by area.collectAsStateWithLifecycle()
            val edges = touchEdges()
            val tokens = FsTheme.touchControls
            val current = size
            AnimatedVisibility(visible = shown && current != null, enter = fadeIn(FsTheme.motion.fade()), exit = ExitTransition.None) {
                if (current != null) cluster(touchControlsLayout(current.width, current.height, edges, tokens))
            }
        }
    }

    private fun addHint() {
        addOverlayView(R.id.touch_hint, Gravity.TOP or Gravity.CENTER_HORIZONTAL, hideFromAccessibility = false) {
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

    private fun addOverlayView(id: Int, gravity: Int, hideFromAccessibility: Boolean, body: @Composable () -> Unit) {
        val theme = ThemeSetting.theme(activity)
        val avoidCutout = ScreenSetting.avoidCutout(activity)
        val view = ComposeView(activity).apply {
            this.id = id
            descendantFocusability = ViewGroup.FOCUS_BLOCK_DESCENDANTS
            isFocusable = false
            if (hideFromAccessibility) importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
            setViewTreeLifecycleOwner(owner)
            setViewTreeViewModelStoreOwner(owner)
            setViewTreeSavedStateRegistryOwner(owner)
            setContent {
                FsTheme(theme = theme, animateStars = false, starPointer = false) {
                    CompositionLocalProvider(
                        LocalAvoidCutout provides avoidCutout,
                        LocalLayoutDirection provides LayoutDirection.Ltr,
                        content = body,
                    )
                }
            }
        }
        owner.resume()
        activity.addContentView(view, FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, gravity))
    }
}

/**
 * The window's safe area for the controls, in dp: bars and the cutout (per the setting), and the
 * side and bottom gesture zones. The top is the pause button's, which keeps to the safe area.
 */
@Composable
private fun touchEdges(): TouchEdges {
    val density = LocalDensity.current
    val safe = WindowInsets.fsSafeDrawing
    val insets = safe.union(WindowInsets.systemGestures)
    return with(density) {
        TouchEdges(
            left = insets.getLeft(this, LayoutDirection.Ltr).toDp().value,
            top = safe.getTop(this).toDp().value,
            right = insets.getRight(this, LayoutDirection.Ltr).toDp().value,
            bottom = insets.getBottom(this).toDp().value,
        )
    }
}

/** Sees a real gamepad's input and touches on their way to the activity, passing all of it on. */
private class InputWatcher(
    val wrapped: Window.Callback,
    private val onEvent: (TouchControlsEvent) -> Unit,
) : Window.Callback by wrapped {

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN && event.fromRealGamepad() && isPadKey(event.keyCode)) {
            onEvent(TouchControlsEvent.RealPadInput)
        }
        return wrapped.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.fromRealGamepad() && PadAxes.any { abs(event.getAxisValue(it)) >= PUSHED }) {
            onEvent(TouchControlsEvent.RealPadInput)
        }
        return wrapped.dispatchGenericMotionEvent(event)
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) onEvent(TouchControlsEvent.ScreenTouched)
        return wrapped.dispatchTouchEvent(event)
    }

    private fun KeyEvent.fromRealGamepad(): Boolean = device?.let { isRealGamepad(it.sources, it.isVirtual) } == true

    private fun MotionEvent.fromRealGamepad(): Boolean = device?.let { isRealGamepad(it.sources, it.isVirtual) } == true

    private fun isPadKey(keyCode: Int): Boolean = KeyEvent.isGamepadButton(keyCode) || keyCode in DpadKeys

    private companion object {
        /** A stick or trigger pushed this far is the player's, not drift. */
        const val PUSHED = 0.5f
        val PadAxes = intArrayOf(
            MotionEvent.AXIS_X,
            MotionEvent.AXIS_Y,
            MotionEvent.AXIS_Z,
            MotionEvent.AXIS_RZ,
            MotionEvent.AXIS_HAT_X,
            MotionEvent.AXIS_HAT_Y,
            MotionEvent.AXIS_LTRIGGER,
            MotionEvent.AXIS_RTRIGGER,
        )
        val DpadKeys = setOf(
            KeyEvent.KEYCODE_DPAD_UP,
            KeyEvent.KEYCODE_DPAD_DOWN,
            KeyEvent.KEYCODE_DPAD_LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT,
            KeyEvent.KEYCODE_DPAD_CENTER,
        )
    }
}
