package jr.brian.faceship.ui.focus

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import org.junit.Assert.assertEquals
import org.junit.Test

class FocusClearanceTest {

    @Test
    fun `the request grows above and below the control but keeps its width`() {
        val rect = focusClearance(Size(400f, 120f), above = 30f, below = 90f)
        assertEquals(Rect(left = 0f, top = -30f, right = 400f, bottom = 210f), rect)
    }

    @Test
    fun `side room grows both ends of a tile in a row`() {
        val rect = focusClearance(Size(200f, 120f), above = 30f, below = 90f, side = 14f)
        assertEquals(Rect(left = -14f, top = -30f, right = 214f, bottom = 210f), rect)
    }

    @Test
    fun `no clearance asks for the bare bounds`() {
        val rect = focusClearance(Size(400f, 120f), 0f, 0f)
        assertEquals(0f, rect.top, 0f)
        assertEquals(120f, rect.bottom, 0f)
    }

    @Test
    fun `a control asks for everything above it in its item`() {
        val room = roomToItemTop(offset = 500f, height = 80f, above = 60f, below = 120f, viewport = 1080f)
        assertEquals(500f, room, 0f)
    }

    @Test
    fun `the item top is cut so the control still fits the viewport`() {
        val room = roomToItemTop(offset = 1500f, height = 80f, above = 60f, below = 120f, viewport = 1080f)
        assertEquals(820f, room, 0f)
        assertEquals(1080f, 60f + room + 80f + 120f, 0f)
    }

    @Test
    fun `no item room before the list is measured or for a control at the item top`() {
        assertEquals(0f, roomToItemTop(offset = 500f, height = 80f, above = 60f, below = 120f, viewport = 0f), 0f)
        assertEquals(0f, roomToItemTop(offset = 0f, height = 80f, above = 60f, below = 120f, viewport = 1080f), 0f)
    }
}
