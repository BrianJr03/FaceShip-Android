package jr.brian.faceship.deck

import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LoadoutSectionsTest {

    private val a = ModItem("a", enabled = true, position = 1, xmls = listOf("a.xml"))
    private val b = ModItem("b", enabled = false)
    private val loaded = ModsUiState(loading = false, mods = listOf(a, b), selectedMod = "b")

    @Test
    fun `the mods section is the filmstrip with mods, a line toward Mods without`() {
        assertEquals(ModsSection.Row, modsSection(loaded, cardShown = true))
        assertEquals("the filmstrip stays under the checklist", ModsSection.Row, modsSection(loaded, cardShown = false))
        assertEquals(ModsSection.Empty, modsSection(ModsUiState(loading = false), cardShown = true))
    }

    @Test
    fun `nothing shows under the card while loading or with no card to point to`() {
        assertEquals(ModsSection.Hidden, modsSection(ModsUiState(loading = true, mods = listOf(a)), cardShown = true))
        assertEquals(ModsSection.Hidden, modsSection(ModsUiState(loading = false), cardShown = false))
    }

    @Test
    fun `the focused mod's line under the filmstrip shows only on one screen`() {
        assertNull(belowRowDetails(loaded, deckShowing = true))
        assertEquals(b, belowRowDetails(loaded, deckShowing = false))
    }

    @Test
    fun `the line steps aside while a mod is carried`() {
        assertNull(belowRowDetails(loaded.copy(carrying = "a"), deckShowing = false))
    }

    @Test
    fun `with nothing focused yet the line follows the first mod`() {
        assertEquals(a, belowRowDetails(loaded.copy(selectedMod = null), deckShowing = false))
    }
}
