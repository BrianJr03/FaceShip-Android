package jr.brian.faceship.touch

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * What the touch controls hold on the virtual [pad], by pointer: each control and the stick track
 * the finger that pressed them, so lifting one finger never lets go of another's control, and a
 * control held by two fingers stays down until both lift. [releaseAll] lets go of everything (a
 * canceled gesture, focus lost, the controls hidden), and later events from those fingers are
 * ignored. Main thread only; [pressed] and [stickHeld] are snapshot state for drawing.
 */
class TouchControlsInput(private val pad: TouchPad) {

    private val holders = mutableMapOf<Long, TouchControl>()
    private var stickPointer: Long? = null

    var pressed: Set<TouchControl> by mutableStateOf(emptySet())
        private set

    var stickHeld: Boolean by mutableStateOf(false)
        private set

    /** [control] pressed by [pointer]; true when that made it go down (for a haptic tick). */
    fun press(control: TouchControl, pointer: Long): Boolean {
        if (pointer in holders) return false
        val wasDown = control in holders.values
        holders[pointer] = control
        if (!wasDown) send(control, down = true)
        pressed = holders.values.toSet()
        return !wasDown
    }

    /** [pointer] lifted from its control; the control goes up once no finger holds it. */
    fun release(pointer: Long) {
        val control = holders.remove(pointer) ?: return
        if (control !in holders.values) send(control, down = false)
        pressed = holders.values.toSet()
    }

    /** [pointer] touched the stick's zone; false while another finger has the stick. */
    fun stickDown(pointer: Long): Boolean {
        if (stickPointer != null) return false
        stickPointer = pointer
        stickHeld = true
        return true
    }

    /** The stick pushed to [x], [y] (-1 to 1, y up) by [pointer], when that finger still has it. */
    fun stickMove(pointer: Long, x: Float, y: Float) {
        if (stickPointer != pointer) return
        pad.setAxis(TouchPadAxis.LEFT_X, x)
        pad.setAxis(TouchPadAxis.LEFT_Y, y)
    }

    /** [pointer] lifted from the stick, which centers. */
    fun stickUp(pointer: Long) {
        if (stickPointer != pointer) return
        centerStick()
    }

    fun releaseAll() {
        val held = holders.values.toSet()
        holders.clear()
        held.forEach { send(it, down = false) }
        pressed = emptySet()
        if (stickPointer != null) centerStick()
    }

    private fun centerStick() {
        stickPointer = null
        stickHeld = false
        pad.setAxis(TouchPadAxis.LEFT_X, 0f)
        pad.setAxis(TouchPadAxis.LEFT_Y, 0f)
    }

    private fun send(control: TouchControl, down: Boolean) {
        when (val input = control.pad) {
            is TouchPadControl.Press -> pad.setButton(input.button, down)
            is TouchPadControl.Push -> pad.setAxis(input.axis, if (down) input.value else 0f)
        }
    }
}
