package jr.brian.faceship.deck

import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Test

class RailWidthTest {

    @Test
    fun `a wide screen gives the rail about a third`() {
        assertEquals(420.dp, railWidth(1200.dp))
    }

    @Test
    fun `a narrow landscape screen keeps the minimum width`() {
        assertEquals(RailMinWidth, railWidth(800.dp))
    }

    @Test
    fun `a phone held upright gets half the width instead of crashing`() {
        assertEquals(205.5.dp, railWidth(411.dp))
    }
}
