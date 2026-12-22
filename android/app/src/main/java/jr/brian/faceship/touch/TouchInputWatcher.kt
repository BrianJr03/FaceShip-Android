package jr.brian.faceship.touch

import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Window
import kotlin.math.abs

/** Sees a real gamepad's input and touches on their way to the activity, passing all of it on. */
internal class InputWatcher(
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
