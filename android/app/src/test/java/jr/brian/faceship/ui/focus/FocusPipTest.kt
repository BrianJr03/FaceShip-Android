package jr.brian.faceship.ui.focus

import androidx.compose.ui.geometry.Size
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.themeart.ArtLoad
import jr.brian.faceship.ui.theme.fsSkyFor
import kotlin.math.hypot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FocusPipTest {

    @Test
    fun `only Galaxy has the pip`() {
        assertTrue(fsSkyFor(ThemeChoice.Galaxy).focusPip)
        ThemeChoice.entries.filter { it != ThemeChoice.Galaxy }.forEach {
            assertFalse(it.key, fsSkyFor(it).focusPip)
        }
    }

    @Test
    fun `turning the Star Pointer off drops the pip and nothing else`() {
        val off = fsSkyFor(ThemeChoice.Galaxy, starPointer = false)
        assertFalse(off.focusPip)
        assertEquals(fsSkyFor(ThemeChoice.Galaxy).copy(focusPip = false), off)
        ThemeChoice.entries.filter { it != ThemeChoice.Galaxy }.forEach {
            assertEquals(it.key, fsSkyFor(it), fsSkyFor(it, starPointer = false))
        }
    }

    @Test
    fun `a theme without the pip never shows one`() {
        ArtLoad.entries.forEach { assertEquals(FocusPipLook.None, focusPipLook(themeHasPip = false, load = it)) }
    }

    @Test
    fun `the Star Pointer shows once loaded, the drawn star without art, nothing while decoding`() {
        assertEquals(FocusPipLook.Art, focusPipLook(themeHasPip = true, load = ArtLoad.Shown))
        assertEquals(FocusPipLook.Star, focusPipLook(themeHasPip = true, load = ArtLoad.Fallback))
        assertEquals(FocusPipLook.None, focusPipLook(themeHasPip = true, load = ArtLoad.Waiting))
        assertEquals(ArtLoad.Fallback, ArtLoad.of(path = null, loaded = false, failed = false))
    }

    @Test
    fun `the pip turns as it arrives and settles straight, never under reduced motion`() {
        assertEquals(15f, focusPipTurn(0f, 15f, reduced = false), DELTA)
        assertEquals(7.5f, focusPipTurn(0.5f, 15f, reduced = false), DELTA)
        assertEquals(0f, focusPipTurn(1f, 15f, reduced = false), DELTA)
        listOf(0f, 0.5f, 1f).forEach { assertEquals(0f, focusPipTurn(it, 15f, reduced = true), DELTA) }
    }

    @Test
    fun `the pip sits at the top end corner within the ring's room`() {
        val center = focusPipCenter(Size(200f, 48f), pip = 14f, ringRoom = 6f)
        assertEquals(186f, center.x, DELTA)
        assertEquals(-6f, center.y - 7f, DELTA)
        assertEquals(14f, focusPipCenter(Size(200f, 48f), pip = 14f, ringRoom = 6f, rtl = true).x, DELTA)
        assertEquals(7f, focusPipCenter(Size(10f, 48f), pip = 14f, ringRoom = 6f).x, DELTA)
    }

    @Test
    fun `the drawn star has five points up top at its radius`() {
        val points = starPoints(10f)
        assertEquals(10, points.size)
        assertEquals(0f, points[0].x, DELTA)
        assertEquals(-10f, points[0].y, DELTA)
        points.forEachIndexed { i, p ->
            val expected = if (i % 2 == 0) 10f else 4.5f
            assertEquals(expected, hypot(p.x, p.y), DELTA)
        }
    }

    private companion object {
        const val DELTA = 0.001f
    }
}
