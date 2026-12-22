package jr.brian.faceship.touch

import android.view.InputDevice
import jr.brian.faceship.touch.TouchControlsState.PadAttach
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchControlsRulesTest {

    private fun TouchControlsState.after(vararg events: TouchControlsEvent) = events.fold(this) { state, event -> state.reduce(event) }

    private val attached = arrayOf(TouchControlsEvent.AttachStarted, TouchControlsEvent.Attached)

    @Test
    fun `auto with no gamepad attaches at the start and shows once the pad is in`() {
        val start = TouchControlsState(TouchControlsMode.Auto, realPadConnected = false)
        assertTrue(start.shouldAttach)
        assertFalse(start.visible)

        val attaching = start.after(TouchControlsEvent.AttachStarted)
        assertFalse(attaching.shouldAttach)
        assertFalse(attaching.visible)

        val shown = attaching.after(TouchControlsEvent.Attached)
        assertTrue(shown.visible)
        assertFalse(shown.shouldAttach)
    }

    @Test
    fun `a gamepad connected at the start (the Thor's own) means no pad and no controls`() {
        TouchControlsMode.entries.forEach { mode ->
            val start = TouchControlsState(mode, realPadConnected = true)
            assertFalse("$mode", start.shouldAttach)
            assertFalse("$mode", start.visible)
            assertFalse("$mode after a touch", start.after(TouchControlsEvent.ScreenTouched).shouldAttach)
        }
    }

    @Test
    fun `off never attaches or shows`() {
        val off = TouchControlsState(TouchControlsMode.Off, realPadConnected = false)
        assertFalse(off.shouldAttach)
        assertFalse(off.after(*attached).visible)
        assertFalse(off.after(TouchControlsEvent.RealPadsChanged(false), TouchControlsEvent.ScreenTouched).shouldAttach)
    }

    @Test
    fun `auto hides on a gamepad press, keeps the pad, and comes back on a touch`() {
        val shown = TouchControlsState(TouchControlsMode.Auto, realPadConnected = false).after(*attached)
        val pressed = shown.after(TouchControlsEvent.RealPadInput)
        assertFalse(pressed.visible)
        assertEquals(PadAttach.Attached, pressed.attach)
        assertFalse(pressed.shouldAttach)

        val touched = pressed.after(TouchControlsEvent.ScreenTouched)
        assertTrue(touched.visible)
        assertEquals(PadAttach.Attached, touched.attach)
    }

    @Test
    fun `auto comes back as soon as the last gamepad disconnects`() {
        val hidden = TouchControlsState(TouchControlsMode.Auto, realPadConnected = false)
            .after(*attached, TouchControlsEvent.RealPadsChanged(true), TouchControlsEvent.RealPadInput)
        assertFalse(hidden.visible)
        assertTrue(hidden.after(TouchControlsEvent.RealPadsChanged(false)).visible)
    }

    @Test
    fun `on stays shown after a gamepad press`() {
        val shown = TouchControlsState(TouchControlsMode.On, realPadConnected = false).after(*attached)
        assertTrue(shown.after(TouchControlsEvent.RealPadInput).visible)
    }

    @Test
    fun `a gamepad gone mid-run lets the pad attach then`() {
        val start = TouchControlsState(TouchControlsMode.Auto, realPadConnected = true)
        val gone = start.after(TouchControlsEvent.RealPadsChanged(false))
        assertTrue(gone.shouldAttach)
        assertTrue(gone.after(*attached).visible)
    }

    @Test
    fun `a gamepad that comes back while attaching never undoes the attach`() {
        val attaching = TouchControlsState(TouchControlsMode.Auto, realPadConnected = false).after(TouchControlsEvent.AttachStarted)
        val joined = attaching.after(TouchControlsEvent.RealPadsChanged(true), TouchControlsEvent.Attached)
        assertEquals(PadAttach.Attached, joined.attach)
        assertTrue(joined.visible)
    }

    @Test
    fun `hidden while paused`() {
        val shown = TouchControlsState(TouchControlsMode.On, realPadConnected = false).after(*attached)
        val paused = shown.after(TouchControlsEvent.Paused(true))
        assertFalse(paused.visible)
        assertTrue(paused.after(TouchControlsEvent.Paused(false)).visible)
    }

    @Test
    fun `a refused pad is never asked for again`() {
        val failed = TouchControlsState(TouchControlsMode.Auto, realPadConnected = false)
            .after(TouchControlsEvent.AttachStarted, TouchControlsEvent.AttachFailed)
        assertFalse(failed.shouldAttach)
        assertFalse(failed.visible)
        assertFalse(failed.after(TouchControlsEvent.ScreenTouched).shouldAttach)
    }

    @Test
    fun `real gamepads are gamepads and joysticks that are not virtual`() {
        assertTrue(isRealGamepad(InputDevice.SOURCE_GAMEPAD or InputDevice.SOURCE_KEYBOARD, virtual = false))
        assertTrue(isRealGamepad(InputDevice.SOURCE_JOYSTICK, virtual = false))
        assertFalse(isRealGamepad(InputDevice.SOURCE_GAMEPAD, virtual = true))
        assertFalse(isRealGamepad(InputDevice.SOURCE_KEYBOARD, virtual = false))
        assertFalse(isRealGamepad(InputDevice.SOURCE_TOUCHSCREEN, virtual = false))
    }
}
