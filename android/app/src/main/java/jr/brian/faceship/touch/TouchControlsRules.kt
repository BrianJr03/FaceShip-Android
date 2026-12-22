package jr.brian.faceship.touch

import android.view.InputDevice

/**
 * When the touch controls show and when their virtual pad attaches, for one run of the game.
 *
 * - The pad attaches only while no real gamepad is connected (next to one it could become the
 *   second player's), and only when the controls are about to show: at the start, or later once
 *   the last real gamepad is gone (Off never attaches).
 * - It never detaches mid-run: the game presses + when every gamepad vanishes. It goes with the
 *   game's process. A real gamepad connected after it simply joins it (the game merges them).
 * - Auto shows the controls until a real gamepad is pressed and again on the next touch, or as
 *   soon as the last real gamepad disconnects. On shows them all run once attached. Neither
 *   shows while the pause overlay is open (or the game is quitting), nor before the pad is in.
 */
data class TouchControlsState(
    val mode: TouchControlsMode,
    val realPadConnected: Boolean,
    /** Auto: a real gamepad was pressed since the last touch. */
    val realPadInUse: Boolean = false,
    val paused: Boolean = false,
    val attach: PadAttach = PadAttach.None,
) {
    enum class PadAttach { None, Attaching, Attached, Failed }

    private val wanted: Boolean
        get() = when (mode) {
            TouchControlsMode.Off -> false
            TouchControlsMode.On -> true
            TouchControlsMode.Auto -> !realPadInUse
        }

    /** Time to attach the pad: wanted, none attached or on its way, and no real gamepad next to it. */
    val shouldAttach: Boolean get() = wanted && attach == PadAttach.None && !realPadConnected

    val visible: Boolean get() = wanted && attach == PadAttach.Attached && !paused

    fun reduce(event: TouchControlsEvent): TouchControlsState = when (event) {
        TouchControlsEvent.RealPadInput -> copy(realPadConnected = true, realPadInUse = true)
        TouchControlsEvent.ScreenTouched -> copy(realPadInUse = false)
        is TouchControlsEvent.RealPadsChanged ->
            if (event.connected) copy(realPadConnected = true) else copy(realPadConnected = false, realPadInUse = false)
        is TouchControlsEvent.Paused -> copy(paused = event.paused)
        TouchControlsEvent.AttachStarted -> if (attach == PadAttach.None) copy(attach = PadAttach.Attaching) else this
        TouchControlsEvent.Attached -> copy(attach = PadAttach.Attached)
        TouchControlsEvent.AttachFailed -> copy(attach = PadAttach.Failed)
    }
}

sealed interface TouchControlsEvent {
    /** A button, D-pad or pushed stick on a real gamepad. */
    data object RealPadInput : TouchControlsEvent

    /** A finger down anywhere on the game's window. */
    data object ScreenTouched : TouchControlsEvent

    /** A real gamepad connected or disconnected: whether any is connected now. */
    data class RealPadsChanged(val connected: Boolean) : TouchControlsEvent

    /** The pause overlay opened or closed (or the game is quitting). */
    data class Paused(val paused: Boolean) : TouchControlsEvent

    data object AttachStarted : TouchControlsEvent
    data object Attached : TouchControlsEvent
    data object AttachFailed : TouchControlsEvent
}

/** A real gamepad or joystick (the Thor's built-in one included); never a keyboard or the touch screen. */
fun isRealGamepad(sources: Int, virtual: Boolean): Boolean =
    !virtual && (sources.hasSource(InputDevice.SOURCE_GAMEPAD) || sources.hasSource(InputDevice.SOURCE_JOYSTICK))

private fun Int.hasSource(source: Int): Boolean = this and source == source
