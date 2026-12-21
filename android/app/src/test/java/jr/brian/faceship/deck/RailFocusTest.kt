package jr.brian.faceship.deck

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RailFocusTest {

    @Test
    fun `select asks for the rail from the showcase and back`() {
        val toRail = RailFocusState().reduce(RailFocusIntent.Switch)
        assertEquals(DeckPane.Rail, toRail.moveTo)
        val inRail = toRail.reduce(RailFocusIntent.Entered(DeckPane.Rail))
        assertEquals(RailFocusState(pane = DeckPane.Rail), inRail)
        assertEquals(DeckPane.Showcase, inRail.reduce(RailFocusIntent.Switch).moveTo)
    }

    @Test
    fun `back from the rail goes to the showcase and does nothing there`() {
        val inRail = RailFocusState(pane = DeckPane.Rail)
        assertEquals(DeckPane.Showcase, inRail.reduce(RailFocusIntent.Back).moveTo)
        assertEquals(RailFocusState(), RailFocusState().reduce(RailFocusIntent.Back))
    }

    @Test
    fun `focus landing on its own follows where it is and keeps a pending move elsewhere`() {
        val asked = RailFocusState().reduce(RailFocusIntent.Switch)
        // A tab's first focus lands in the showcase before the move to the rail is made.
        val landed = asked.reduce(RailFocusIntent.Entered(DeckPane.Showcase))
        assertEquals(DeckPane.Showcase, landed.pane)
        assertEquals(DeckPane.Rail, landed.moveTo)
    }

    @Test
    fun `a tried move is not tried again`() {
        val moved = RailFocusState().reduce(RailFocusIntent.Switch).reduce(RailFocusIntent.Moved)
        assertNull(moved.moveTo)
        assertEquals(DeckPane.Showcase, moved.pane)
    }

    @Test
    fun `select switches panes only on one screen`() {
        assertEquals(DeckKey.SwitchPane, DeckKeys.of(KeyEvent.KEYCODE_BUTTON_SELECT))
        assertTrue(DeckKey.SwitchPane.answeredWith(deckShowing = false))
        assertFalse(DeckKey.SwitchPane.answeredWith(deckShowing = true))
    }

    @Test
    fun `shoulders and start work with or without the bottom screen`() {
        listOf(DeckKey.PreviousTab, DeckKey.NextTab, DeckKey.Play).forEach { key ->
            assertTrue(key.answeredWith(deckShowing = true))
            assertTrue(key.answeredWith(deckShowing = false))
        }
    }

    @Test
    fun `panes swap`() {
        assertEquals(DeckPane.Rail, DeckPane.Showcase.other)
        assertEquals(DeckPane.Showcase, DeckPane.Rail.other)
    }

    @Test
    fun `a recreated activity sends focus back to the deck when it was there`() {
        val restored = restoredRailFocus(DeckPane.Rail)
        assertEquals(DeckPane.Rail, restored.moveTo)
        assertTrue(restored.restoring)
        assertEquals(RailFocusState(), restoredRailFocus(DeckPane.Showcase))
        assertEquals(RailFocusState(), restoredRailFocus(null))
    }

    @Test
    fun `a restore outlasts the showcase's own first focus and ends in the deck`() {
        val restored = restoredRailFocus(DeckPane.Rail)
        val showcaseFirst = restored.reduce(RailFocusIntent.Entered(DeckPane.Showcase))
        assertEquals(DeckPane.Rail, showcaseFirst.moveTo)
        assertTrue(showcaseFirst.restoring)
        assertEquals(RailFocusState(pane = DeckPane.Rail), showcaseFirst.reduce(RailFocusIntent.Entered(DeckPane.Rail)))
        assertFalse(restored.reduce(RailFocusIntent.Moved).restoring)
    }

    @Test
    fun `select during a restore is a normal move`() {
        val switched = restoredRailFocus(DeckPane.Rail).reduce(RailFocusIntent.Switch)
        assertFalse(switched.restoring)
    }
}
