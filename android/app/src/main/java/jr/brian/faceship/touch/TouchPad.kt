package jr.brian.faceship.touch

import kotlinx.coroutines.delay

/**
 * The touch controls' virtual gamepad, attached to the game's SDL (`:game` process only). The
 * game reads it as any gamepad, through the player's gamepad bindings ([DefaultRemoteMap] has
 * the defaults). Safe from any thread: each SDL call takes SDL's joystick lock.
 */
interface TouchPad {
    fun attach(): TouchPadAttach
    fun detach()

    /** False when the pad isn't attached or SDL refused. */
    fun setButton(button: TouchPadButton, down: Boolean): Boolean

    /** Sticks -1 to 1 with y up; triggers 0 (at rest) to 1. False when not attached or refused. */
    fun setAxis(axis: TouchPadAxis, value: Float): Boolean
}

private const val ATTACH_RETRY_MS = 500L

/**
 * Attaches [pad], asking again while the game hasn't started SDL's gamepads (however long its
 * start takes; cancel to stop). False when SDL refused it.
 */
suspend fun attachWhenReady(pad: TouchPad): Boolean {
    while (true) {
        when (pad.attach()) {
            is TouchPadAttach.Attached -> return true
            TouchPadAttach.Failed -> return false
            TouchPadAttach.NotYet -> delay(ATTACH_RETRY_MS)
        }
    }
}

sealed interface TouchPadAttach {
    data class Attached(val sdlId: Int) : TouchPadAttach

    /** The game hasn't started SDL's gamepads yet; ask again shortly. */
    data object NotYet : TouchPadAttach

    /** SDL isn't loaded here or refused the pad; game.log has the reason. */
    data object Failed : TouchPadAttach
}

/** SDL's standard gamepad buttons, by their `SDL_GamepadButton` value. */
enum class TouchPadButton(val sdl: Int) {
    SOUTH(0),
    EAST(1),
    WEST(2),
    NORTH(3),
    BACK(4),
    GUIDE(5),
    START(6),
    LEFT_STICK(7),
    RIGHT_STICK(8),
    LEFT_SHOULDER(9),
    RIGHT_SHOULDER(10),
    DPAD_UP(11),
    DPAD_DOWN(12),
    DPAD_LEFT(13),
    DPAD_RIGHT(14),
}

/** SDL's standard gamepad axes, by their `SDL_GamepadAxis` value. */
enum class TouchPadAxis(val sdl: Int) {
    LEFT_X(0),
    LEFT_Y(1),
    RIGHT_X(2),
    RIGHT_Y(3),
    LEFT_TRIGGER(4),
    RIGHT_TRIGGER(5),
}

/** One input on the pad: a button pressed, or an axis pushed to a value. */
sealed interface TouchPadControl {
    data class Press(val button: TouchPadButton) : TouchPadControl
    data class Push(val axis: TouchPadAxis, val value: Float) : TouchPadControl
}

/** What the game's Wii Remote and Nunchuk read, for placing touch controls. */
enum class RemoteInput { A, B, Z, C, PLUS, MINUS, DPAD_UP, DPAD_DOWN, DPAD_LEFT, DPAD_RIGHT, SHAKE, STICK, POINTER }

/**
 * The pad input that gives each Remote input with the game's default gamepad bindings
 * (`sb4_settings::bindings::default_gamepad`); a player who rebinds in the game's settings changes
 * this. STICK is the left stick (also its Y), POINTER the right stick, which moves the pointer
 * rather than placing it. One and Two have no default binding.
 */
object DefaultRemoteMap {
    val primary: Map<RemoteInput, TouchPadControl> = mapOf(
        RemoteInput.A to TouchPadControl.Press(TouchPadButton.SOUTH),
        RemoteInput.B to TouchPadControl.Push(TouchPadAxis.RIGHT_TRIGGER, 1f),
        RemoteInput.Z to TouchPadControl.Push(TouchPadAxis.LEFT_TRIGGER, 1f),
        RemoteInput.C to TouchPadControl.Press(TouchPadButton.LEFT_SHOULDER),
        RemoteInput.PLUS to TouchPadControl.Press(TouchPadButton.START),
        RemoteInput.MINUS to TouchPadControl.Press(TouchPadButton.BACK),
        RemoteInput.DPAD_UP to TouchPadControl.Press(TouchPadButton.DPAD_UP),
        RemoteInput.DPAD_DOWN to TouchPadControl.Press(TouchPadButton.DPAD_DOWN),
        RemoteInput.DPAD_LEFT to TouchPadControl.Press(TouchPadButton.DPAD_LEFT),
        RemoteInput.DPAD_RIGHT to TouchPadControl.Press(TouchPadButton.DPAD_RIGHT),
        RemoteInput.SHAKE to TouchPadControl.Press(TouchPadButton.WEST),
        RemoteInput.STICK to TouchPadControl.Push(TouchPadAxis.LEFT_X, 1f),
        RemoteInput.POINTER to TouchPadControl.Push(TouchPadAxis.RIGHT_X, 1f),
    )

    /** The default second bindings. */
    val secondary: Map<RemoteInput, TouchPadControl> = mapOf(
        RemoteInput.A to TouchPadControl.Press(TouchPadButton.RIGHT_SHOULDER),
        RemoteInput.B to TouchPadControl.Press(TouchPadButton.EAST),
        RemoteInput.SHAKE to TouchPadControl.Press(TouchPadButton.NORTH),
    )
}
