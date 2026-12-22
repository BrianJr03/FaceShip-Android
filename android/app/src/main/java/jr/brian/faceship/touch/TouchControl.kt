package jr.brian.faceship.touch

import androidx.annotation.StringRes
import jr.brian.faceship.R
import jr.brian.faceship.touch.TouchPadControl.Press
import jr.brian.faceship.touch.TouchPadControl.Push
import kotlin.math.abs

/**
 * Every input on the touch pad, each straight to its SDL gamepad button or axis (triggers pulled
 * all the way while held). The game reads them through the player's gamepad bindings, so they
 * mean what a real pad's would: with the defaults ([DefaultRemoteMap]) X and Y shake (spin).
 */
enum class TouchControl(val pad: TouchPadControl) {
    A(Press(TouchPadButton.SOUTH)),
    B(Press(TouchPadButton.EAST)),
    X(Press(TouchPadButton.WEST)),
    Y(Press(TouchPadButton.NORTH)),
    LB(Press(TouchPadButton.LEFT_SHOULDER)),
    RB(Press(TouchPadButton.RIGHT_SHOULDER)),
    LT(Push(TouchPadAxis.LEFT_TRIGGER, 1f)),
    RT(Push(TouchPadAxis.RIGHT_TRIGGER, 1f)),
    Back(Press(TouchPadButton.BACK)),
    Start(Press(TouchPadButton.START)),
    L3(Press(TouchPadButton.LEFT_STICK)),
    R3(Press(TouchPadButton.RIGHT_STICK)),
    DpadUp(Press(TouchPadButton.DPAD_UP)),
    DpadDown(Press(TouchPadButton.DPAD_DOWN)),
    DpadLeft(Press(TouchPadButton.DPAD_LEFT)),
    DpadRight(Press(TouchPadButton.DPAD_RIGHT)),
}

/** The pad's two sticks and the axes each pushes (-1 to 1, y up). */
enum class TouchStick(val xAxis: TouchPadAxis, val yAxis: TouchPadAxis) {
    Left(TouchPadAxis.LEFT_X, TouchPadAxis.LEFT_Y),
    Right(TouchPadAxis.RIGHT_X, TouchPadAxis.RIGHT_Y),
}

/** How a part is drawn and touched. */
enum class TouchShape { Circle, Pill, DPad, FloatingStick, FixedStick }

/**
 * One thing on screen the player can move, resize or hide, labeled as the game's prompts name
 * it for this pad. [key] is what the saved layout stores; [control] is what a button part holds.
 */
enum class TouchPart(
    val key: String,
    @param:StringRes val labelRes: Int,
    val shape: TouchShape,
    val control: TouchControl? = null,
) {
    LeftStick("left_stick", R.string.touch_part_left_stick, TouchShape.FloatingStick),
    RightStick("right_stick", R.string.touch_part_right_stick, TouchShape.FixedStick),
    DPad("dpad", R.string.touch_part_dpad, TouchShape.DPad),
    A("a", R.string.touch_button_a, TouchShape.Circle, TouchControl.A),
    B("b", R.string.touch_button_b, TouchShape.Circle, TouchControl.B),
    X("x", R.string.touch_button_x, TouchShape.Circle, TouchControl.X),
    Y("y", R.string.touch_button_y, TouchShape.Circle, TouchControl.Y),
    LB("lb", R.string.touch_button_lb, TouchShape.Pill, TouchControl.LB),
    RB("rb", R.string.touch_button_rb, TouchShape.Pill, TouchControl.RB),
    LT("lt", R.string.touch_button_lt, TouchShape.Pill, TouchControl.LT),
    RT("rt", R.string.touch_button_rt, TouchShape.Pill, TouchControl.RT),
    Back("back", R.string.touch_button_back, TouchShape.Pill, TouchControl.Back),
    Start("start", R.string.touch_button_start, TouchShape.Pill, TouchControl.Start),
    L3("l3", R.string.touch_button_l3, TouchShape.Circle, TouchControl.L3),
    R3("r3", R.string.touch_button_r3, TouchShape.Circle, TouchControl.R3),
    ;

    /** Drawn as a circle, so it overlaps others by its circle rather than its rect. */
    val round: Boolean get() = shape == TouchShape.Circle || shape == TouchShape.FixedStick

    companion object {
        fun fromKey(key: String): TouchPart? = entries.firstOrNull { it.key == key }
    }
}

/**
 * The D-pad direction for a finger at [x], [y] on a D-pad [size] wide from its top left: the arm
 * the finger is nearest by angle, or none in the middle ([deadShare] of the size across).
 */
fun dpadDirection(x: Float, y: Float, size: Float, deadShare: Float): TouchControl? {
    val dx = x - size / 2f
    val dy = y - size / 2f
    val dead = size * deadShare / 2f
    if (dx * dx + dy * dy < dead * dead) return null
    return if (abs(dx) >= abs(dy)) {
        if (dx < 0f) TouchControl.DpadLeft else TouchControl.DpadRight
    } else {
        if (dy < 0f) TouchControl.DpadUp else TouchControl.DpadDown
    }
}
