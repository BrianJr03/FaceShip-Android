package jr.brian.faceship.dual

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DisplayTopologyTest {

    @Test
    fun `only the default display is a single screen`() {
        assertEquals(ScreenLayout.Single, DisplayTopology.layoutOf(listOf(0)))
        assertEquals(ScreenLayout.Single, DisplayTopology.layoutOf(emptyList()))
    }

    @Test
    fun `the first other display is the bottom one`() {
        assertEquals(ScreenLayout.Dual(4), DisplayTopology.layoutOf(listOf(0, 4)))
        assertEquals(ScreenLayout.Dual(4), DisplayTopology.layoutOf(listOf(4, 0, 7)))
    }

    @Test
    fun `presentation-only list without the top display still finds the bottom`() {
        assertEquals(ScreenLayout.Dual(4), DisplayTopology.layoutOf(listOf(4)))
    }

    @Test
    fun `tracker falls back to one screen when the bottom display goes and back when it returns`() {
        var ids = listOf(0, 4)
        val tracker = DisplayTopologyTracker { ids }
        assertEquals(ScreenLayout.Dual(4), tracker.layout)

        ids = listOf(0)
        assertTrue(tracker.refresh())
        assertEquals(ScreenLayout.Single, tracker.layout)

        ids = listOf(0, 4)
        assertTrue(tracker.refresh())
        assertEquals(ScreenLayout.Dual(4), tracker.layout)
    }

    @Test
    fun `tracker reports no change when the displays did not change`() {
        val tracker = DisplayTopologyTracker { listOf(0, 4) }
        assertFalse(tracker.refresh())
    }

    @Test
    fun `tracker follows a bottom display that comes back with a new id`() {
        var ids = listOf(0, 4)
        val tracker = DisplayTopologyTracker { ids }
        ids = listOf(0, 5)
        assertTrue(tracker.refresh())
        assertEquals(ScreenLayout.Dual(5), tracker.layout)
    }

    @Test
    fun `a turned off bottom screen lays out for one screen`() {
        assertEquals(ScreenLayout.Dual(4), ScreenLayout.Dual(4).usedWhen(enabled = true))
        assertEquals(ScreenLayout.Single, ScreenLayout.Dual(4).usedWhen(enabled = false))
        assertEquals(ScreenLayout.Single, ScreenLayout.Single.usedWhen(enabled = true))
    }
}
