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
    fun `the focused mod's details go to the deck with two screens, under the filmstrip with one`() {
        assertEquals(b, deckDetails(loaded, rail = false, naming = false))
        assertNull(belowRowDetails(loaded, deckShowing = true))

        assertNull(deckDetails(loaded, rail = true, naming = false))
        assertEquals(b, belowRowDetails(loaded, deckShowing = false))
    }

    @Test
    fun `details step aside while naming a loadout, carrying a mod or loading`() {
        assertNull(deckDetails(loaded, rail = false, naming = true))
        assertNull(belowRowDetails(loaded.copy(carrying = "a"), deckShowing = false))
        assertNull(deckDetails(ModsUiState(loading = true, mods = listOf(a)), rail = false, naming = false))
    }

    @Test
    fun `with nothing focused yet the details follow the first mod`() {
        assertEquals(a, deckDetails(loaded.copy(selectedMod = null), rail = false, naming = false))
    }
}
