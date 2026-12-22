package jr.brian.faceship.touch

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchControlsInputTest {

    private val pad = RecordingPad()
    private val input = TouchControlsInput(pad)

    @Test
    fun `a press holds its button until its own finger lifts`() {
        assertTrue(input.press(TouchControl.A, 1L))
        assertTrue(input.press(TouchControl.X, 2L))
        assertEquals(setOf(TouchPadButton.SOUTH, TouchPadButton.WEST), pad.buttonsDown)

        input.release(2L)
        assertEquals(setOf(TouchPadButton.SOUTH), pad.buttonsDown)
        assertEquals(setOf(TouchControl.A), input.pressed)

        input.release(2L)
        assertEquals(setOf(TouchPadButton.SOUTH), pad.buttonsDown)
        input.release(1L)
        assertTrue(pad.buttonsDown.isEmpty())
        assertTrue(input.pressed.isEmpty())
    }

    @Test
    fun `A and RT held by two thumbs at once both stay down, for the title screen`() {
        assertTrue(input.press(TouchControl.A, 1L))
        assertTrue(input.press(TouchControl.RT, 2L))
        assertEquals(setOf(TouchPadButton.SOUTH), pad.buttonsDown)
        assertEquals(1f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        assertEquals(setOf(TouchControl.A, TouchControl.RT), input.pressed)

        input.release(1L)
        assertTrue(pad.buttonsDown.isEmpty())
        assertEquals(1f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        input.release(2L)
        assertEquals(0f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
    }

    @Test
    fun `a button held by two fingers stays down until both lift`() {
        assertTrue(input.press(TouchControl.A, 1L))
        assertFalse(input.press(TouchControl.A, 2L))
        input.release(1L)
        assertEquals(setOf(TouchPadButton.SOUTH), pad.buttonsDown)
        input.release(2L)
        assertTrue(pad.buttonsDown.isEmpty())
    }

    @Test
    fun `LT and RT are pulled fully and let back to rest`() {
        input.press(TouchControl.RT, 1L)
        input.press(TouchControl.LT, 2L)
        assertEquals(1f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        assertEquals(1f, pad.axes[TouchPadAxis.LEFT_TRIGGER])
        input.release(1L)
        input.release(2L)
        assertEquals(0f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_TRIGGER])
    }

    @Test
    fun `a D-pad finger slides between arms and lets go off them`() {
        assertTrue(input.slide(1L, TouchControl.DpadUp))
        assertEquals(setOf(TouchPadButton.DPAD_UP), pad.buttonsDown)
        assertFalse(input.slide(1L, TouchControl.DpadUp))
        assertTrue(input.slide(1L, TouchControl.DpadLeft))
        assertEquals(setOf(TouchPadButton.DPAD_LEFT), pad.buttonsDown)
        assertFalse(input.slide(1L, null))
        assertTrue(pad.buttonsDown.isEmpty())
        input.slide(1L, TouchControl.DpadDown)
        input.release(1L)
        assertTrue(pad.buttonsDown.isEmpty())
    }

    @Test
    fun `each stick follows only the finger that took it and centers on lift`() {
        assertTrue(input.stickDown(TouchStick.Left, 5L))
        assertFalse(input.stickDown(TouchStick.Left, 6L))
        assertTrue(input.stickDown(TouchStick.Right, 6L))
        input.stickMove(TouchStick.Left, 5L, 0.5f, -1f)
        input.stickMove(TouchStick.Left, 6L, 1f, 1f)
        input.stickMove(TouchStick.Right, 6L, -1f, 0.25f)
        assertEquals(0.5f, pad.axes[TouchPadAxis.LEFT_X])
        assertEquals(-1f, pad.axes[TouchPadAxis.LEFT_Y])
        assertEquals(-1f, pad.axes[TouchPadAxis.RIGHT_X])
        assertEquals(0.25f, pad.axes[TouchPadAxis.RIGHT_Y])

        input.stickUp(TouchStick.Left, 6L)
        assertTrue(input.isHeld(TouchStick.Left))
        input.stickUp(TouchStick.Left, 5L)
        assertFalse(input.isHeld(TouchStick.Left))
        assertTrue(input.isHeld(TouchStick.Right))
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_X])
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_Y])
        assertEquals(-1f, pad.axes[TouchPadAxis.RIGHT_X])
        assertTrue(input.stickDown(TouchStick.Left, 7L))
    }

    @Test
    fun `release all lets go of everything and ignores those fingers after`() {
        input.press(TouchControl.A, 1L)
        input.press(TouchControl.RT, 2L)
        input.slide(4L, TouchControl.DpadRight)
        input.stickDown(TouchStick.Left, 3L)
        input.stickMove(TouchStick.Left, 3L, 1f, 0f)

        input.releaseAll()
        assertTrue(pad.buttonsDown.isEmpty())
        assertEquals(0f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_X])
        assertTrue(input.pressed.isEmpty())
        assertTrue(input.sticksHeld.isEmpty())

        val sent = pad.sent
        input.stickMove(TouchStick.Left, 3L, 1f, 1f)
        input.slide(4L, TouchControl.DpadUp)
        input.release(1L)
        input.stickUp(TouchStick.Left, 3L)
        assertEquals(sent, pad.sent)
    }

    @Test
    fun `release all with nothing held sends nothing`() {
        input.releaseAll()
        assertEquals(0, pad.sent)
    }
}

private class RecordingPad : TouchPad {
    val buttonsDown = mutableSetOf<TouchPadButton>()
    val axes = mutableMapOf<TouchPadAxis, Float>()
    var sent = 0

    override fun attach(): TouchPadAttach = TouchPadAttach.Attached(1)

    override fun detach() = Unit

    override fun setButton(button: TouchPadButton, down: Boolean): Boolean {
        sent++
        if (down) buttonsDown += button else buttonsDown -= button
        return true
    }

    override fun setAxis(axis: TouchPadAxis, value: Float): Boolean {
        sent++
        axes[axis] = value
        return true
    }
}
