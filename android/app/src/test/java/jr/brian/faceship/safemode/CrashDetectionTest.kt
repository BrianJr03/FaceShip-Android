package jr.brian.faceship.safemode

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CrashDetectionTest {

    private val game = "jr.brian.faceship:game"
    private val launch = 1_700_000_000_500L

    private fun detect(
        launchedAt: Long? = launch,
        reports: List<CrashFile> = emptyList(),
        exits: List<ProcessExit> = emptyList(),
    ) = lastCrash(launchedAt, reports, exits, game)

    @Test
    fun `no launch recorded means no crash, whatever is there`() {
        assertNull(
            detect(
                launchedAt = null,
                reports = listOf(CrashFile("crash-20261214-101500.txt", launch + 5_000)),
                exits = listOf(ProcessExit(game, crashed = true, atMillis = launch + 5_000)),
            ),
        )
    }

    @Test
    fun `a report written after the launch is the crash`() {
        val crash = detect(reports = listOf(CrashFile("crash-20261214-101500.txt", launch + 5_000)))

        assertEquals(LastCrash("crash-20261214-101500.txt", launch + 5_000), crash)
    }

    @Test
    fun `reports from before the launch are an older run's`() {
        assertNull(detect(reports = listOf(CrashFile("crash-20261214-101500.txt", launch - 60_000))))
    }

    @Test
    fun `a report in the launch's own second counts, as file times can be whole seconds`() {
        val sameSecond = launch - launch % 1000
        assertEquals(
            "crash-20261214-101500.txt",
            detect(reports = listOf(CrashFile("crash-20261214-101500.txt", sameSecond)))?.reportName,
        )
    }

    @Test
    fun `the newest report wins, and other files are ignored`() {
        val crash = detect(
            reports = listOf(
                CrashFile("crash-20261214-101500.txt", launch + 1_000),
                CrashFile("crash-20261214-101500-2.txt", launch + 2_000),
                CrashFile("notes.txt", launch + 9_000),
                CrashFile("crash-notes.txt", launch + 9_000),
            ),
        )

        assertEquals("crash-20261214-101500-2.txt", crash?.reportName)
    }

    @Test
    fun `a crash of the game's process without a report still counts`() {
        val crash = detect(exits = listOf(ProcessExit(game, crashed = true, atMillis = launch + 3_000)))

        assertEquals(LastCrash(reportName = null, atMillis = launch + 3_000), crash)
    }

    @Test
    fun `exits that aren't the game's crash after the launch are ignored`() {
        assertNull(
            detect(
                exits = listOf(
                    ProcessExit(game, crashed = false, atMillis = launch + 3_000),
                    ProcessExit("jr.brian.faceship", crashed = true, atMillis = launch + 3_000),
                    ProcessExit(game, crashed = true, atMillis = launch - 3_000),
                ),
            ),
        )
    }

    @Test
    fun `a report is preferred over the process exit`() {
        val crash = detect(
            reports = listOf(CrashFile("crash-20261214-101500.txt", launch + 1_000)),
            exits = listOf(ProcessExit(game, crashed = true, atMillis = launch + 2_000)),
        )

        assertEquals("crash-20261214-101500.txt", crash?.reportName)
    }

    @Test
    fun `report names follow the game's own check`() {
        assertTrue(isCrashReport("crash-20261214-101500.txt"))
        assertTrue(isCrashReport("crash-20261214-101500-12.txt"))
        assertFalse(isCrashReport("crash-notes.txt"))
        assertFalse(isCrashReport("crash-20261214-1015.txt"))
        assertFalse(isCrashReport("crash-20261214-101500.txt.bak"))
        assertFalse(isCrashReport("../crash-20261214-101500.txt"))
    }
}
