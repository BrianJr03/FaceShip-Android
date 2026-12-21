package jr.brian.faceship.safemode

import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CrashSuggestionTest {

    private val aOn = ModItem("a", enabled = true, position = 1)
    private val bOn = ModItem("b", enabled = true, position = 2)
    private val cOff = ModItem("c", enabled = false)

    private fun intents(lastMod: String?, mods: List<ModItem>, canPlay: Boolean = true, hasReport: Boolean = true) =
        crashSuggestion(lastMod, mods, canPlay, hasReport).actions.map { it.intent }

    @Test
    fun `the suspect is the last mod turned on while it is still on`() {
        assertEquals("b", suspectMod("b", listOf(aOn, bOn, cOff)))
    }

    @Test
    fun `a last mod turned off since or gone falls back to the only one on`() {
        assertEquals("a", suspectMod("c", listOf(aOn, cOff)))
        assertEquals("a", suspectMod("gone", listOf(aOn)))
        assertEquals("a", suspectMod(null, listOf(aOn, cOff)))
    }

    @Test
    fun `no suspect when the last mod is unknown and several are on, or none are`() {
        assertNull(suspectMod(null, listOf(aOn, bOn)))
        assertNull(suspectMod("c", listOf(aOn, bOn, cOff)))
        assertNull(suspectMod("c", listOf(cOff)))
    }

    @Test
    fun `play without mods comes first, then turn off the suspect, keep, report`() {
        assertEquals(
            listOf(
                SafeModeIntent.Play(noMods = true),
                SafeModeIntent.TurnOffMod("b"),
                SafeModeIntent.Dismiss,
                SafeModeIntent.ViewReport,
            ),
            intents("b", listOf(aOn, bOn)),
        )
    }

    @Test
    fun `turn off is first while the game can't start`() {
        assertEquals(
            listOf(SafeModeIntent.TurnOffMod("b"), SafeModeIntent.Dismiss),
            intents("b", listOf(aOn, bOn), canPlay = false, hasReport = false),
        )
    }

    @Test
    fun `with mods on, dismiss reads Keep my mods and turn off names the mod`() {
        val actions = crashSuggestion("b", listOf(aOn, bOn), canPlay = true, hasReport = false).actions
        assertEquals(R.string.safe_mode_keep_mods, actions.single { it.intent == SafeModeIntent.Dismiss }.labelRes)
        assertEquals("b", actions.single { it.intent is SafeModeIntent.TurnOffMod }.labelArg)
    }

    @Test
    fun `with no mods on, only a plain Dismiss and the report are offered`() {
        val suggestion = crashSuggestion(null, listOf(cOff), canPlay = true, hasReport = true)
        assertNull(suggestion.suspect)
        assertEquals(listOf(SafeModeIntent.Dismiss, SafeModeIntent.ViewReport), suggestion.actions.map { it.intent })
        assertEquals(R.string.safe_mode_dismiss, suggestion.actions.first().labelRes)
    }
}
