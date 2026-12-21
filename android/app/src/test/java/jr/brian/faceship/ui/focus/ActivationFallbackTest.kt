package jr.brian.faceship.ui.focus

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ActivationFallbackTest {

    private val fallback = ActivationFallback()
    private val pressed = mutableListOf<String>()

    private fun focus(name: String): Any = Any().also { token -> fallback.onFocused(token) { pressed += name } }

    private fun press(keyCode: Int = KeyEvent.KEYCODE_BUTTON_A): Pair<Boolean, Boolean> =
        fallback.onUnhandledKey(keyCode, down = true, repeatCount = 0) to
            fallback.onUnhandledKey(keyCode, down = false, repeatCount = 0)

    @Test
    fun `an unhandled A activates the focused control once and consumes its up`() {
        focus("play")

        assertEquals(true to true, press())
        assertEquals(listOf("play"), pressed)
    }

    @Test
    fun `repeats of a held A don't activate again`() {
        focus("play")

        fallback.onUnhandledKey(KeyEvent.KEYCODE_BUTTON_A, down = true, repeatCount = 0)
        assertTrue(fallback.onUnhandledKey(KeyEvent.KEYCODE_BUTTON_A, down = true, repeatCount = 1))
        assertEquals(listOf("play"), pressed)
    }

    @Test
    fun `nothing focused leaves the key to the system`() {
        assertEquals(false to false, press())
        assertTrue(pressed.isEmpty())
    }

    @Test
    fun `other keys are never taken`() {
        focus("play")

        assertEquals(false to false, press(KeyEvent.KEYCODE_BUTTON_B))
        assertFalse(fallback.onUnhandledKey(KeyEvent.KEYCODE_DPAD_RIGHT, down = true, repeatCount = 0))
        assertTrue(pressed.isEmpty())
    }

    @Test
    fun `an up whose down went elsewhere is not taken`() {
        focus("play")

        assertFalse(fallback.onUnhandledKey(KeyEvent.KEYCODE_BUTTON_A, down = false, repeatCount = 0))
    }

    @Test
    fun `the latest focused control wins and the earlier one returns when it goes`() {
        focus("view report")
        val close = focus("close")

        press()
        fallback.onUnfocused(close)
        press(KeyEvent.KEYCODE_DPAD_CENTER)

        assertEquals(listOf("close", "view report"), pressed)
    }
}
