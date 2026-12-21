package jr.brian.faceship.browse

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rail's Install card keeps gamepad focus through its button swaps (T44). */
class DeckCardFocusHoldTest {

    @Test
    fun `a failure right after the download still moves focus to Install`() {
        val hold = DeckCardFocusHold()
        hold.onFocusChanged(true)
        assertTrue(hold.follow(DeckCardFocus.Cancel))
        hold.settle()

        assertTrue(hold.follow(DeckCardFocus.Card))
        // Cancel leaves with focus before the card is asked, then the install fails a frame later.
        hold.onFocusChanged(false)
        assertTrue(hold.follow(DeckCardFocus.Install))

        hold.onFocusChanged(true)
        hold.settle()
        assertTrue(hold.inCard)
    }

    @Test
    fun `a cancel by the user moves focus from Cancel to Install`() {
        val hold = DeckCardFocusHold()
        hold.onFocusChanged(true)
        assertTrue(hold.follow(DeckCardFocus.Cancel))
        hold.settle()
        assertTrue(hold.follow(DeckCardFocus.Install))
    }

    @Test
    fun `focus left in the showcase stays there`() {
        val hold = DeckCardFocusHold()
        hold.onFocusChanged(true)
        hold.onFocusChanged(false)
        assertFalse(hold.follow(DeckCardFocus.Cancel))
        assertFalse(DeckCardFocusHold().follow(DeckCardFocus.Install))
    }

    @Test
    fun `a move that never lands lets go`() {
        val hold = DeckCardFocusHold()
        hold.onFocusChanged(true)
        assertTrue(hold.follow(DeckCardFocus.Card))
        hold.onFocusChanged(false)
        hold.settle()
        assertFalse(hold.follow(DeckCardFocus.Install))
    }

    @Test
    fun `the offer hands focus to the showcase`() {
        val hold = DeckCardFocusHold()
        hold.onFocusChanged(true)
        assertFalse(hold.follow(DeckCardFocus.Offer))
        hold.onFocusChanged(false)
        assertFalse(hold.follow(DeckCardFocus.Install))
    }
}
