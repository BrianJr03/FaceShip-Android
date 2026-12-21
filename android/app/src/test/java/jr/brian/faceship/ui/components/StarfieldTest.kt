package jr.brian.faceship.ui.components

import jr.brian.faceship.ui.theme.FsSky
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class StarfieldTest {

    private val sky = FsSky()

    @Test
    fun sameSeedGivesTheSameSky() {
        assertEquals(seededStars(SEED, sky), seededStars(SEED, sky))
        assertNotEquals(seededStars(SEED, sky), seededStars(SEED + 1, sky))
    }

    @Test
    fun starsStayInTheFieldAndInTheirAlphaRange() {
        val stars = seededStars(SEED, sky)
        assertEquals(sky.starCount + sky.sparkleCount, stars.size)
        assertEquals(sky.sparkleCount, stars.count { it.sparkle })
        stars.forEach { star ->
            assertTrue(star.x in 0f..1f && star.y in 0f..1f && star.size in 0f..1f)
            assertTrue(star.alpha in sky.starAlphaMin..sky.starAlphaMax)
        }
    }

    @Test
    fun twinkleDimsByDepthHalfwayAndRestoresAtThePhase() {
        assertEquals(0.8f, twinkleAlpha(alpha = 0.8f, phase = 0f, cycle = 0f, depth = 0.5f), DELTA)
        assertEquals(0.4f, twinkleAlpha(alpha = 0.8f, phase = 0f, cycle = 0.5f, depth = 0.5f), DELTA)
        assertEquals(0.8f, twinkleAlpha(alpha = 0.8f, phase = 0.25f, cycle = 0.75f, depth = 0.5f), DELTA)
    }

    @Test
    fun driftMovesTowardTheStartAndWrapsWithoutASeam() {
        assertEquals(0.4f, driftX(x = 0.5f, cycle = 0.1f, lanes = 1), DELTA)
        assertEquals(0.3f, driftX(x = 0.5f, cycle = 0.1f, lanes = 2), DELTA)
        assertEquals(0.9f, driftX(x = 0.1f, cycle = 0.2f, lanes = 1), DELTA)
        // The end of a cycle matches its start, so the restart doesn't jump.
        assertEquals(driftX(x = 0.3f, cycle = 0f, lanes = 2), driftX(x = 0.3f, cycle = 1f, lanes = 2), DELTA)
    }

    private companion object {
        const val SEED = 7
        const val DELTA = 1e-4f
    }
}
