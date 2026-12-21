package jr.brian.faceship.settings

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenSettingTest {

    @Test
    fun `the bottom screen is used only with the setting on and no debug extra`() {
        assertTrue(ScreenSetting.secondScreenEnabled(useSecondScreen = true, forcedSingleScreen = false))
        assertFalse(ScreenSetting.secondScreenEnabled(useSecondScreen = false, forcedSingleScreen = false))
        assertFalse(ScreenSetting.secondScreenEnabled(useSecondScreen = true, forcedSingleScreen = true))
        assertFalse(ScreenSetting.secondScreenEnabled(useSecondScreen = false, forcedSingleScreen = true))
    }
}
