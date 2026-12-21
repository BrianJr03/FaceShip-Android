package jr.brian.faceship.home

import jr.brian.faceship.safemode.SafeModeIntent
import org.junit.Assert.assertEquals
import org.junit.Test

class CrashBannerActionsTest {

    private fun intents(modsOn: Boolean, canPlay: Boolean, turnOffMod: String?, hasReport: Boolean) =
        crashBannerActions(modsOn, canPlay, turnOffMod, hasReport).map { it.intent }

    @Test
    fun `every action shows in order with Dismiss last`() {
        assertEquals(
            listOf(
                SafeModeIntent.Play(noMods = true),
                SafeModeIntent.TurnOffMod("a"),
                SafeModeIntent.ViewReport,
                SafeModeIntent.Dismiss,
            ),
            intents(modsOn = true, canPlay = true, turnOffMod = "a", hasReport = true),
        )
    }

    @Test
    fun `Dismiss is the only action when nothing else applies`() {
        assertEquals(
            listOf(SafeModeIntent.Dismiss),
            intents(modsOn = false, canPlay = true, turnOffMod = null, hasReport = false),
        )
    }

    @Test
    fun `no Play without mods while the game can't start`() {
        assertEquals(
            listOf(SafeModeIntent.ViewReport, SafeModeIntent.Dismiss),
            intents(modsOn = true, canPlay = false, turnOffMod = null, hasReport = true),
        )
    }

    @Test
    fun `turn off names the mod in its label`() {
        val turnOff = crashBannerActions(modsOn = true, canPlay = true, turnOffMod = "a", hasReport = false)
            .single { it.intent is SafeModeIntent.TurnOffMod }
        assertEquals("a", turnOff.labelArg)
    }
}
