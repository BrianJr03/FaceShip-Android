package jr.brian.faceship.touch

import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchPadTest {

    @Test
    fun buttonsAndAxesAreSdlsStandardGamepadInOrder() {
        // The pad is SDL's default virtual gamepad: joystick button i is SDL_GamepadButton i.
        assertEquals((0..14).toList(), TouchPadButton.entries.map { it.sdl })
        assertEquals((0..5).toList(), TouchPadAxis.entries.map { it.sdl })
    }

    @Test
    fun defaultMapCoversEveryRemoteInputOnce() {
        assertEquals(RemoteInput.entries.toSet(), DefaultRemoteMap.primary.keys)
        val used = DefaultRemoteMap.primary.values + DefaultRemoteMap.secondary.values
        assertEquals(used.size, used.toSet().size)
    }

    @Test
    fun defaultMapMatchesTheGamesDefaultGamepadBindings() {
        val map = DefaultRemoteMap.primary
        assertEquals(TouchPadControl.Press(TouchPadButton.SOUTH), map[RemoteInput.A])
        assertEquals(TouchPadControl.Push(TouchPadAxis.RIGHT_TRIGGER, 1f), map[RemoteInput.B])
        assertEquals(TouchPadControl.Push(TouchPadAxis.LEFT_TRIGGER, 1f), map[RemoteInput.Z])
        assertEquals(TouchPadControl.Press(TouchPadButton.LEFT_SHOULDER), map[RemoteInput.C])
        assertEquals(TouchPadControl.Press(TouchPadButton.WEST), map[RemoteInput.SHAKE])
        assertEquals(TouchPadControl.Press(TouchPadButton.RIGHT_SHOULDER), DefaultRemoteMap.secondary[RemoteInput.A])
    }

    @Test
    fun attachCodes() {
        assertEquals(TouchPadAttach.Attached(7), attachResult(7))
        assertEquals(TouchPadAttach.NotYet, attachResult(0))
        assertEquals(TouchPadAttach.Failed, attachResult(-1))
    }

    @Test
    fun probeSpecs() {
        assertEquals(TouchPadProbe.Plan(30_000, listOf(TouchPadButton.SOUTH)), TouchPadProbe.parse("30"))
        assertEquals(
            TouchPadProbe.Plan(5_000, listOf(TouchPadButton.SOUTH, TouchPadButton.EAST)),
            TouchPadProbe.parse(" 5,south+East "),
        )
        assertEquals(TouchPadProbe.Plan(0, listOf(TouchPadButton.SOUTH)), TouchPadProbe.parse("0,"))
        assertNull(TouchPadProbe.parse(null))
        assertNull(TouchPadProbe.parse("soon"))
        assertNull(TouchPadProbe.parse("-1"))
        assertNull(TouchPadProbe.parse("5,jump"))
    }

    @Test
    fun attachWaitsWhileTheGamesGamepadsAreNotUp() = runTest {
        val pad = FakeTouchPad(listOf(TouchPadAttach.NotYet, TouchPadAttach.NotYet, TouchPadAttach.Attached(3)))
        assertTrue(attachWhenReady(pad))
        assertEquals(3, pad.attaches)
    }

    @Test
    fun attachGivesUpOnFailure() = runTest {
        val pad = FakeTouchPad(listOf(TouchPadAttach.Failed))
        assertFalse(attachWhenReady(pad))
        assertEquals(1, pad.attaches)
    }
}

private class FakeTouchPad(private val answers: List<TouchPadAttach>) : TouchPad {
    var attaches = 0

    override fun attach(): TouchPadAttach = answers[minOf(attaches++, answers.lastIndex)]

    override fun detach() = Unit

    override fun setButton(button: TouchPadButton, down: Boolean) = true

    override fun setAxis(axis: TouchPadAxis, value: Float) = true
}
