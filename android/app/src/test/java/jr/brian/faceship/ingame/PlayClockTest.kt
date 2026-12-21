package jr.brian.faceship.ingame

import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Test

class PlayClockTest {

    // The same patterns as ingame_time_minutes and ingame_time_hours.
    private val minutes = "%1\$02d:%2\$02d"
    private val hours = "%1\$d:%2\$02d:%3\$02d"

    private fun format(millis: Long) = formatPlayTime(millis, minutes, hours, Locale.ROOT)

    @Test
    fun `under an hour is mm ss`() {
        assertEquals("00:00", format(0))
        assertEquals("00:59", format(59_999))
        assertEquals("05:07", format(307_000))
        assertEquals("59:59", format(3_599_999))
    }

    @Test
    fun `an hour or more is h mm ss`() {
        assertEquals("1:00:00", format(3_600_000))
        assertEquals("1:05:07", format(3_907_000))
        assertEquals("12:00:01", format(43_201_000))
    }

    @Test
    fun `negative time is zero`() {
        assertEquals("00:00", format(-5_000))
    }

    @Test
    fun `the clock counts only while resumed`() {
        var now = 1_000L
        val clock = PlayClock { now }
        assertEquals(0L, clock.elapsedMillis())
        clock.resume()
        now += 5_000
        assertEquals(5_000L, clock.elapsedMillis())
        clock.pause()
        now += 60_000
        assertEquals(5_000L, clock.elapsedMillis())
        clock.resume()
        clock.resume()
        now += 2_000
        assertEquals(7_000L, clock.elapsedMillis())
    }
}
