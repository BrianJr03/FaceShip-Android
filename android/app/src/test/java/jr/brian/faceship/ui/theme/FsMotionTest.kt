package jr.brian.faceship.ui.theme

import org.junit.Assert.assertEquals
import org.junit.Test

class FsMotionTest {

    @Test
    fun starsMoveOnlyWhenTheSettingIsOnAndTheSystemAllowsMotion() {
        assertEquals(true, FsMotion(reduced = false, animateStars = true).starsMove)
        assertEquals(false, FsMotion(reduced = false, animateStars = false).starsMove)
        assertEquals(false, FsMotion(reduced = true, animateStars = true).starsMove)
        assertEquals(false, FsMotion(reduced = true, animateStars = false).starsMove)
    }

    @Test
    fun starsAnimateByDefault() {
        assertEquals(true, FsMotion(reduced = false).starsMove)
    }
}
