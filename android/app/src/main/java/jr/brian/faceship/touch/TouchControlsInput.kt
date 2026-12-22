package jr.brian.faceship.touch

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * What the touch controls hold on the virtual [pad], by pointer: each control and each stick
 * track the finger that pressed them, so lifting one finger never lets go of another's control
 * (A held with one thumb and RT with the other both stay down), and a control held by two fingers
 * stays down until both lift. [releaseAll] lets go of everything (a canceled gesture, focus lost,
 * the controls hidden), and later events from those fingers are ignored. Main thread only;
 * [pressed] and [sticksHeld] are snapshot state for drawing.
 */
class TouchControlsInput(private val pad: TouchPad) {

    private val holders = mutableMapOf<Long, TouchControl>()
    private val stickPointers = mutableMapOf<TouchStick, Long>()

    /** Fingers [releaseAll] let go of, ignored until they lift. */
    private val canceled = mutableSetOf<Long>()

    var pressed: Set<TouchControl> by mutableStateOf(emptySet())
        private set

    var sticksHeld: Set<TouchStick> by mutableStateOf(emptySet())
        private set

    /** [control] pressed by [pointer]; true when that made it go down (for a haptic tick). */
    fun press(control: TouchControl, pointer: Long): Boolean {
        if (pointer in holders || pointer in canceled) return false
        val wasDown = control in holders.values
        holders[pointer] = control
        if (!wasDown) send(control, down = true)
        pressed = holders.values.toSet()
        return !wasDown
    }

    /**
     * [pointer] slid onto [control] (a D-pad finger moving between arms), or off every arm with
     * null; true when that put a control down. A finger [releaseAll] let go of stays let go.
     */
    fun slide(pointer: Long, control: TouchControl?): Boolean {
        if (pointer in canceled) return false
        val current = holders[pointer]
        if (current == control) return false
        if (current != null) release(pointer)
        return control != null && press(control, pointer)
    }

    /** [pointer] lifted from its control; the control goes up once no finger holds it. */
    fun release(pointer: Long) {
        canceled -= pointer
        val control = holders.remove(pointer) ?: return
        if (control !in holders.values) send(control, down = false)
        pressed = holders.values.toSet()
    }

    /** [pointer] touched [stick]; false while another finger has it. */
    fun stickDown(stick: TouchStick, pointer: Long): Boolean {
        if (stick in stickPointers) return false
        stickPointers[stick] = pointer
        sticksHeld = stickPointers.keys.toSet()
        return true
    }

    /** [stick] pushed to [x], [y] (-1 to 1, y up) by [pointer], when that finger still has it. */
    fun stickMove(stick: TouchStick, pointer: Long, x: Float, y: Float) {
        if (stickPointers[stick] != pointer) return
        pad.setAxis(stick.xAxis, x)
        pad.setAxis(stick.yAxis, y)
    }

    /** [pointer] lifted from [stick], which centers. */
    fun stickUp(stick: TouchStick, pointer: Long) {
        if (stickPointers[stick] != pointer) return
        center(stick)
    }

    fun isHeld(stick: TouchStick): Boolean = stick in sticksHeld

    fun releaseAll() {
        val held = holders.values.toSet()
        canceled += holders.keys
        holders.clear()
        held.forEach { send(it, down = false) }
        pressed = emptySet()
        stickPointers.keys.toList().forEach(::center)
    }

    private fun center(stick: TouchStick) {
        stickPointers.remove(stick)
        sticksHeld = stickPointers.keys.toSet()
        pad.setAxis(stick.xAxis, 0f)
        pad.setAxis(stick.yAxis, 0f)
    }

    private fun send(control: TouchControl, down: Boolean) {
        when (val input = control.pad) {
            is TouchPadControl.Press -> pad.setButton(input.button, down)
            is TouchPadControl.Push -> pad.setAxis(input.axis, if (down) input.value else 0f)
        }
    }
}
