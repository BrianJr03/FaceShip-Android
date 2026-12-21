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
}
