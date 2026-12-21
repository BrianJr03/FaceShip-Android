package jr.brian.faceship.ingame

import java.io.File
import java.nio.file.Files
import java.time.ZoneOffset
import jr.brian.faceship.safemode.isCrashReport
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ProblemReportTest {

    private val root: File = Files.createTempDirectory("reports").toFile()
    private val dir = File(root, "sb4-recomp/crashes")
    private val log = File(root, "game.log")

    // 2025-12-21 10:05:00 UTC
    private var now = 1_766_311_500_000L

    private val report = ProblemReport(
        problem = ProblemKind.Graphics,
        playedMillis = 3_907_000L,
        mods = ActiveMods.On(listOf("Alpha", "Beta")),
        appVersion = "1.0",
    )

    private fun writer() = ProblemReportWriter(dir, log, now = { now }, zone = ZoneOffset.UTC)

    @After
    fun cleanUp() {
        root.deleteRecursively()
    }

    @Test
    fun `a report has the problem, the run and the log's last lines`() {
        log.writeText((1..300).joinToString("\n", postfix = "\n") { "line $it" })
        val name = writer().write(report).getOrThrow()
        assertEquals("report-20251221-100500.txt", name)
        val text = File(dir, name).readText()
        assertTrue(text.contains("Problem: graphics"))
        assertTrue(text.contains("Time played: 1:05:07"))
        assertTrue(text.contains("  1. Alpha\n  2. Beta\n"))
        assertTrue(text.contains("Last 200 lines of game.log:\nline 101\n"))
        assertTrue(text.endsWith("line 300\n"))
        assertFalse(text.contains("line 100\n"))
    }

    @Test
    fun `a missing log still writes a report`() {
        val name = writer().write(report).getOrThrow()
        assertTrue(File(dir, name).readText().contains("game.log could not be read."))
    }

    @Test
    fun `reports in the same second get a number and never look like crash reports`() {
        val first = writer().write(report).getOrThrow()
        val second = writer().write(report).getOrThrow()
        assertEquals("report-20251221-100500-2.txt", second)
        assertTrue(ProblemReportWriter.isProblemReport(first))
        assertTrue(ProblemReportWriter.isProblemReport(second))
        assertFalse(isCrashReport(first))
    }

    @Test
    fun `only the newest reports are kept and crash reports are left alone`() {
        dir.mkdirs()
        val crash = File(dir, "crash-20200101-000000.txt").apply { writeText("crash") }
        repeat(ProblemReportWriter.KEPT + 3) {
            writer().write(report).getOrThrow()
            now += 1_000
        }
        val reports = dir.list().orEmpty().filter(ProblemReportWriter::isProblemReport)
        assertEquals(ProblemReportWriter.KEPT, reports.size)
        assertFalse("report-20251221-100500.txt" in reports)
        assertTrue(crash.exists())
    }

    @Test
    fun `unknown and no mods are said plainly`() {
        assertTrue(composeReport(report.copy(mods = ActiveMods.None), "t", emptyList()).contains("  (none)"))
        assertTrue(composeReport(report.copy(mods = ActiveMods.Unknown), "t", null).contains("  (unknown)"))
    }

    @Test
    fun `tail keeps the last lines`() {
        assertEquals(listOf("c", "d"), tailLines(listOf("a", "b", "c", "d"), 2))
        assertEquals(listOf("a"), tailLines(listOf("a"), 5))
    }
}
