package jr.brian.faceship.deck

import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SingleScreenModeTest {

    @Test
    fun `the thor's top screen keeps the rail`() {
        assertEquals(SingleScreenMode.Rail, singleScreenMode(833.dp, 468.dp))
    }

    @Test
    fun `the rail starts where it keeps its minimum width beside a showcase as wide`() {
        assertEquals(SingleScreenMode.Rail, singleScreenMode(RailMinWidth * 2, 400.dp))
        assertEquals(SingleScreenMode.Stacked, singleScreenMode(639.dp, 914.dp))
    }

    @Test
    fun `window size decides, not orientation`() {
        // A portrait tablet wide enough for the rail, and a narrow landscape split screen.
        assertEquals(SingleScreenMode.Rail, singleScreenMode(700.dp, 1000.dp))
        assertEquals(SingleScreenMode.Stacked, singleScreenMode(411.dp, 380.dp))
    }

    @Test
    fun `a phone held upright stacks`() {
        assertEquals(SingleScreenMode.Stacked, singleScreenMode(411.dp, 914.dp))
        assertEquals(SingleScreenMode.Stacked, singleScreenMode(360.dp, 640.dp))
    }

    @Test
    fun `a window both narrow and short stacks too`() {
        assertEquals(SingleScreenMode.Stacked, singleScreenMode(320.dp, 300.dp))
        assertEquals(SingleScreenMode.Stacked, singleScreenMode(0.dp, 0.dp))
    }

    @Test
    fun `cheats is the showcase's only on one screen, and stacked settings too`() {
        assertFalse(deckPanelShown(DeckForm.Stacked, DeckTab.Settings))
        assertFalse(deckPanelShown(DeckForm.Stacked, DeckTab.Cheats))
        assertFalse("the showcase beside the rail has Cheats", deckPanelShown(DeckForm.Rail, DeckTab.Cheats))
        assertTrue(deckPanelShown(DeckForm.Screen, DeckTab.Cheats))
        assertTrue(deckPanelShown(DeckForm.Stacked, DeckTab.Loadout))
        assertTrue(deckPanelShown(DeckForm.Stacked, DeckTab.Discover))
        assertTrue(deckPanelShown(DeckForm.Rail, DeckTab.Settings))
        assertTrue(deckPanelShown(DeckForm.Screen, DeckTab.Settings))
    }

    @Test
    fun `stacked halves share the height, give the keyboard all of it and shrink the deck on settings`() {
        val both = stackedShares(showcaseShown = true, panelShown = true)
        assertEquals(1f, both.showcase!! + both.deck!!, 0.0001f)
        assertTrue(both.deck!! > both.showcase!!)
        assertEquals(StackedShares(showcase = null, deck = 1f), stackedShares(showcaseShown = false, panelShown = true))
        assertEquals(StackedShares(showcase = 1f, deck = null), stackedShares(showcaseShown = true, panelShown = false))
    }

    @Test
    fun `the keyboard is open only for its own tab`() {
        assertTrue(deckKeyboardOpen(DeckTab.Loadout, naming = true, typing = false))
        assertTrue(deckKeyboardOpen(DeckTab.Discover, naming = false, typing = true))
        assertFalse(deckKeyboardOpen(DeckTab.Discover, naming = true, typing = false))
        assertFalse(deckKeyboardOpen(DeckTab.Settings, naming = true, typing = true))
    }

    @Test
    fun `only the rail drops the action row, and only the bottom screen is touch only`() {
        assertTrue(DeckForm.Screen.actionRow)
        assertTrue(DeckForm.Stacked.actionRow)
        assertFalse(DeckForm.Rail.actionRow)
        assertFalse(DeckForm.Screen.oneScreen)
        assertTrue(DeckForm.Rail.oneScreen)
        assertTrue(DeckForm.Stacked.oneScreen)
    }

    @Test
    fun `shoulder hints show only while every label fits beside them`() {
        // 3 tabs of 60 + 2 * 12 = 252, hints 40, 4 gaps of 8 = 32: 324 in all.
        assertTrue(shoulderHintsFit(available = 324, widestLabel = 60, tabPadding = 12, hints = 40, gap = 8, tabs = 3))
        assertFalse(shoulderHintsFit(available = 323, widestLabel = 60, tabPadding = 12, hints = 40, gap = 8, tabs = 3))
    }
}
