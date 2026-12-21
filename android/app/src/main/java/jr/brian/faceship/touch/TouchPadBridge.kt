package jr.brian.faceship.touch

import android.util.Log

/**
 * JNI to libfaceship_front.so (android/front `touchpad.rs`). Only useful in the `:game` process,
 * where SDLActivity has loaded libSDL3.so; elsewhere [attach] answers -1.
 */
internal object TouchPadBridge {

    init {
        System.loadLibrary("faceship_front")
    }

    /** SDL's id for the pad (above 0), 0 until the game starts SDL's gamepads, -1 on failure. */
    @JvmStatic
    external fun attach(): Int

    @JvmStatic
    external fun detach()

    @JvmStatic
    external fun setButton(button: Int, down: Boolean): Boolean

    @JvmStatic
    external fun setAxis(axis: Int, value: Float): Boolean
}

/** The pad in the game's SDL. */
object SdlTouchPad : TouchPad {
    override fun attach(): TouchPadAttach = attachResult(TouchPadBridge.attach())

    override fun detach() = TouchPadBridge.detach()

    override fun setButton(button: TouchPadButton, down: Boolean): Boolean =
        TouchPadBridge.setButton(button.sdl, down)

    override fun setAxis(axis: TouchPadAxis, value: Float): Boolean =
        TouchPadBridge.setAxis(axis.sdl, value)
}

internal fun attachResult(code: Int): TouchPadAttach = when {
    code > 0 -> TouchPadAttach.Attached(code)
    code == 0 -> TouchPadAttach.NotYet
    else -> TouchPadAttach.Failed
}

private const val TAG = "FaceShipTouch"

/** Development builds: logs to logcat everything sent to [pad] and what SDL answered. */
class LoggingTouchPad(private val pad: TouchPad) : TouchPad {
    override fun attach(): TouchPadAttach = pad.attach().also { Log.i(TAG, "attach: $it") }

    override fun detach() {
        pad.detach()
        Log.i(TAG, "detach")
    }

    override fun setButton(button: TouchPadButton, down: Boolean): Boolean =
        pad.setButton(button, down).also { Log.i(TAG, "button $button ${if (down) "down" else "up"}: sent=$it") }

    override fun setAxis(axis: TouchPadAxis, value: Float): Boolean =
        pad.setAxis(axis, value).also { Log.i(TAG, "axis $axis $value: sent=$it") }
}
