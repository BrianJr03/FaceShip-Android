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
        assertTrue(input.press(TouchControl.Spin, 2L))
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
    fun `a button held by two fingers stays down until both lift`() {
        assertTrue(input.press(TouchControl.A, 1L))
        assertFalse(input.press(TouchControl.A, 2L))
        input.release(1L)
        assertEquals(setOf(TouchPadButton.SOUTH), pad.buttonsDown)
        input.release(2L)
        assertTrue(pad.buttonsDown.isEmpty())
    }

    @Test
    fun `B and Z are the triggers, pushed fully and let back to rest`() {
        input.press(TouchControl.B, 1L)
        input.press(TouchControl.Z, 2L)
        assertEquals(1f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        assertEquals(1f, pad.axes[TouchPadAxis.LEFT_TRIGGER])
        input.release(1L)
        input.release(2L)
        assertEquals(0f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_TRIGGER])
    }

    @Test
    fun `the stick follows only the finger that took it and centers on lift`() {
        assertTrue(input.stickDown(5L))
        assertFalse(input.stickDown(6L))
        input.stickMove(5L, 0.5f, -1f)
        input.stickMove(6L, 1f, 1f)
        assertEquals(0.5f, pad.axes[TouchPadAxis.LEFT_X])
        assertEquals(-1f, pad.axes[TouchPadAxis.LEFT_Y])

        input.stickUp(6L)
        assertTrue(input.stickHeld)
        input.stickUp(5L)
        assertFalse(input.stickHeld)
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_X])
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_Y])
        assertTrue(input.stickDown(6L))
    }

    @Test
    fun `release all lets go of everything and ignores those fingers after`() {
        input.press(TouchControl.A, 1L)
        input.press(TouchControl.B, 2L)
        input.stickDown(3L)
        input.stickMove(3L, 1f, 0f)

        input.releaseAll()
        assertTrue(pad.buttonsDown.isEmpty())
        assertEquals(0f, pad.axes[TouchPadAxis.RIGHT_TRIGGER])
        assertEquals(0f, pad.axes[TouchPadAxis.LEFT_X])
        assertTrue(input.pressed.isEmpty())
        assertFalse(input.stickHeld)

        val sent = pad.sent
        input.stickMove(3L, 1f, 1f)
        input.release(1L)
        input.stickUp(3L)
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
