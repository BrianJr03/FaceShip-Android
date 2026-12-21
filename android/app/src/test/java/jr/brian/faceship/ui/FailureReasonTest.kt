package jr.brian.faceship.ui

import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Test

class FailureReasonTest {
    @Test
    fun keepsTheFailuresOwnMessage() {
        assertEquals("mods folder unreadable", IOException("mods folder unreadable").userReason())
    }
}
