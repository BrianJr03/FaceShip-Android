package jr.brian.faceship.ingame

import android.view.InputDevice
import android.view.KeyEvent
import jr.brian.faceship.ingame.SystemBackKey.Action
import org.junit.Assert.assertEquals
import org.junit.Test

class SystemBackKeyTest {

    private val thorPad = InputDevice.SOURCE_KEYBOARD or InputDevice.SOURCE_GAMEPAD or InputDevice.SOURCE_JOYSTICK
    private val injected = InputDevice.SOURCE_KEYBOARD
    private val mouse = InputDevice.SOURCE_MOUSE

    private fun action(keyCode: Int, action: Int, source: Int, canceled: Boolean = false) =
        SystemBackKey.action(keyCode, action, source, canceled)

    @Test
    fun `the Thor's Back key pauses when let go, and its press never reaches the game`() {
        assertEquals(Action.Consume, action(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_DOWN, thorPad))
        assertEquals(Action.Back, action(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_UP, thorPad))
    }

    @Test
    fun `an injected or navigation bar Back pauses too`() {
        assertEquals(Action.Consume, action(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_DOWN, injected))
        assertEquals(Action.Back, action(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_UP, injected))
    }

    @Test
    fun `a canceled Back does nothing`() {
        assertEquals(Action.Consume, action(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_UP, injected, canceled = true))
    }

    @Test
    fun `Select and the other buttons still go to the game`() {
        for (key in intArrayOf(KeyEvent.KEYCODE_BUTTON_SELECT, KeyEvent.KEYCODE_BUTTON_B, KeyEvent.KEYCODE_BUTTON_START)) {
            assertEquals(Action.PassOn, action(key, KeyEvent.ACTION_DOWN, thorPad))
            assertEquals(Action.PassOn, action(key, KeyEvent.ACTION_UP, thorPad))
        }
    }

    @Test
    fun `a mouse's back button stays with SDL`() {
        assertEquals(Action.PassOn, action(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_UP, mouse))
    }
}
