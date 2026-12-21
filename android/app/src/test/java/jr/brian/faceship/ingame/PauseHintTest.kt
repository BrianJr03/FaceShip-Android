package jr.brian.faceship.ingame

import jr.brian.faceship.settings.FakeSharedPreferences
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PauseHintTest {

    private val prefs = FakeSharedPreferences()

    private fun store() = PauseHintStore(lazyOf(prefs))

    @Test
    fun `the hint shows only with the button hidden and not shown before`() {
        assertTrue(showsPauseHint(pauseButtonShown = false, shownBefore = false))
        assertFalse(showsPauseHint(pauseButtonShown = false, shownBefore = true))
        assertFalse(showsPauseHint(pauseButtonShown = true, shownBefore = false))
        assertFalse(showsPauseHint(pauseButtonShown = true, shownBefore = true))
    }

    @Test
    fun `the hint shows once, across runs`() {
        assertTrue(store().take(pauseButtonShown = false))
        assertFalse(store().take(pauseButtonShown = false))
        assertFalse(store().take(pauseButtonShown = false))
    }

    @Test
    fun `runs with the button shown keep the hint for when it is hidden`() {
        assertFalse(store().take(pauseButtonShown = true))
        assertFalse(prefs.getBoolean(PauseHintStore.KEY_SHOWN, false))
        assertTrue(store().take(pauseButtonShown = false))
    }
}
