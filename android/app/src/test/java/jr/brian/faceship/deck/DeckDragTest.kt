package jr.brian.faceship.deck

import org.junit.Assert.assertEquals
import org.junit.Test

class DeckDragTest {

    private val step = 100f

    @Test
    fun `a drag under half a row stays in place`() {
        val drag = DeckDrag("b", from = 1, offset = 40f)
        assertEquals(1, drag.target(step, count = 3))
        assertEquals(40f, drag.slack(step, count = 3))
    }

    @Test
    fun `dragging down past half a row moves one place and the row stays under the finger`() {
        val drag = DeckDrag("a", from = 0, offset = 160f)
        assertEquals(2, drag.target(step, count = 3))
        assertEquals(-40f, drag.slack(step, count = 3))
        assertEquals(listOf("b", "c", "a"), drag.preview(listOf("a", "b", "c"), step))
    }

    @Test
    fun `dragging up past the top lands first`() {
        val drag = DeckDrag("c", from = 2, offset = -900f)
        assertEquals(0, drag.target(step, count = 3))
        assertEquals(listOf("c", "a", "b"), drag.preview(listOf("a", "b", "c"), step))
    }

    @Test
    fun `before a row is measured the mod stays put`() {
        assertEquals(1, DeckDrag("b", from = 1, offset = 500f).target(0f, count = 3))
    }
}
