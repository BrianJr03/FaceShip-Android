package jr.brian.faceship.touch

import jr.brian.faceship.touch.TouchPadControl.Press
import jr.brian.faceship.touch.TouchPadControl.Push
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchControlMappingTest {

    @Test
    fun `every control goes straight to its SDL gamepad button or axis`() {
        val expected = mapOf(
            TouchControl.A to Press(TouchPadButton.SOUTH),
            TouchControl.B to Press(TouchPadButton.EAST),
            TouchControl.X to Press(TouchPadButton.WEST),
            TouchControl.Y to Press(TouchPadButton.NORTH),
            TouchControl.LB to Press(TouchPadButton.LEFT_SHOULDER),
            TouchControl.RB to Press(TouchPadButton.RIGHT_SHOULDER),
            TouchControl.LT to Push(TouchPadAxis.LEFT_TRIGGER, 1f),
            TouchControl.RT to Push(TouchPadAxis.RIGHT_TRIGGER, 1f),
            TouchControl.Back to Press(TouchPadButton.BACK),
            TouchControl.Start to Press(TouchPadButton.START),
            TouchControl.L3 to Press(TouchPadButton.LEFT_STICK),
            TouchControl.R3 to Press(TouchPadButton.RIGHT_STICK),
            TouchControl.DpadUp to Press(TouchPadButton.DPAD_UP),
            TouchControl.DpadDown to Press(TouchPadButton.DPAD_DOWN),
            TouchControl.DpadLeft to Press(TouchPadButton.DPAD_LEFT),
            TouchControl.DpadRight to Press(TouchPadButton.DPAD_RIGHT),
        )
        assertEquals(TouchControl.entries.toSet(), expected.keys)
        TouchControl.entries.forEach { assertEquals(it.name, expected.getValue(it), it.pad) }
    }

    @Test
    fun `the sticks push their own axes`() {
        assertEquals(TouchPadAxis.LEFT_X to TouchPadAxis.LEFT_Y, TouchStick.Left.xAxis to TouchStick.Left.yAxis)
        assertEquals(TouchPadAxis.RIGHT_X to TouchPadAxis.RIGHT_Y, TouchStick.Right.xAxis to TouchStick.Right.yAxis)
    }

    @Test
    fun `every pad button but Guide has a control, and both triggers do`() {
        val buttons = TouchControl.entries.mapNotNull { (it.pad as? Press)?.button }.toSet()
        assertEquals(TouchPadButton.entries.toSet() - TouchPadButton.GUIDE, buttons)
        val axes = TouchControl.entries.mapNotNull { (it.pad as? Push)?.axis }.toSet()
        assertEquals(setOf(TouchPadAxis.LEFT_TRIGGER, TouchPadAxis.RIGHT_TRIGGER), axes)
    }

    @Test
    fun `X and Y shake with the default bindings, so no separate Spin button is needed`() {
        assertEquals(DefaultRemoteMap.primary.getValue(RemoteInput.SHAKE), TouchControl.X.pad)
        assertEquals(DefaultRemoteMap.secondary.getValue(RemoteInput.SHAKE), TouchControl.Y.pad)
    }

    @Test
    fun `every button part holds its own control and every part has a unique saved key`() {
        TouchPart.entries.filter { it.shape == TouchShape.Circle || it.shape == TouchShape.Pill }.forEach { part ->
            assertEquals(part.name, part.name, part.control?.name)
        }
        assertEquals(TouchPart.entries.size, TouchPart.entries.map { it.key }.toSet().size)
        TouchPart.entries.forEach { assertEquals(it, TouchPart.fromKey(it.key)) }
        assertTrue(TouchPart.entries.filter { it.control == null }.all { it.shape !in setOf(TouchShape.Circle, TouchShape.Pill) })
    }
}
