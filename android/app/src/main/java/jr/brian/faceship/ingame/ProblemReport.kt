package jr.brian.faceship.ingame

import androidx.annotation.StringRes
import java.io.File
import java.io.RandomAccessFile
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import jr.brian.faceship.R

/** What the player says went wrong; [key] is what the report file says. */
enum class ProblemKind(val key: String, @param:StringRes val labelRes: Int) {
    Graphics("graphics", R.string.ingame_problem_graphics),
    Sound("sound", R.string.ingame_problem_sound),
    Slow("slow", R.string.ingame_problem_slow),
    Controls("controls", R.string.ingame_problem_controls),
    Mod("mod", R.string.ingame_problem_mod),
    Other("other", R.string.ingame_problem_other),
}

/** What a report says about the run. */
data class ProblemReport(
    val problem: ProblemKind,
    val playedMillis: Long,
    val mods: ActiveMods,
    val appVersion: String,
)

/**
 * Player reports in the game's crash folder, beside its `crash-*.txt` reports but named
 * `report-YYYYMMDD-HHMMSS[-N].txt`, so crash detection and the game's own pruning leave them be.
 * Each has what went wrong, the run, and the last lines of [log]. The newest [KEPT] are kept.
 */
class ProblemReportWriter(
    private val dir: File,
    private val log: File,
    private val now: () -> Long = System::currentTimeMillis,
    private val zone: ZoneId = ZoneId.systemDefault(),
) {

    /** Writes [report]; the file's name. Blocking: call off the main thread. */
    fun write(report: ProblemReport): Result<String> = runCatching {
        check(dir.isDirectory || dir.mkdirs()) { "no reports folder" }
        val at = Instant.ofEpochMilli(now()).atZone(zone)
        val stamp = NAME_STAMP.format(at)
        val file = generateSequence(1) { it + 1 }
            .map { n -> File(dir, if (n == 1) "$PREFIX$stamp$SUFFIX" else "$PREFIX$stamp-$n$SUFFIX") }
            .first { !it.exists() }
        file.writeText(composeReport(report, TEXT_TIME.format(at), readLogTail()))
        prune()
        file.name
    }

    private fun readLogTail(): List<String>? = runCatching {
        RandomAccessFile(log, "r").use { raf ->
            val from = (raf.length() - LOG_BYTES).coerceAtLeast(0L)
            raf.seek(from)
            val bytes = ByteArray((raf.length() - from).toInt())
            raf.readFully(bytes)
            val lines = bytes.decodeToString().lines().dropLastWhile { it.isEmpty() }
            // A cut first line is only part of one.
            tailLines(if (from > 0) lines.drop(1) else lines, LOG_LINES)
        }
    }.getOrNull()

    private fun prune() {
        dir.listFiles().orEmpty()
            .filter { it.isFile && isProblemReport(it.name) }
            .sortedByDescending { it.name }
            .drop(KEPT)
            .forEach { it.delete() }
    }

    companion object {
        const val KEPT = 10
        const val LOG_LINES = 200
        private const val LOG_BYTES = 64L * 1024
        private const val PREFIX = "report-"
        private const val SUFFIX = ".txt"
        private val NAME_STAMP = DateTimeFormatter.ofPattern("yyyyMMdd-HHmmss", Locale.ROOT)
        private val TEXT_TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss xxx", Locale.ROOT)
        private val REPORT_NAME = Regex("""report-\d{8}-\d{6}(-\d+)?\.txt""")

        fun isProblemReport(name: String): Boolean = REPORT_NAME.matches(name)
    }
}

/** The last [count] of [lines]. */
fun tailLines(lines: List<String>, count: Int): List<String> = lines.takeLast(count.coerceAtLeast(0))

private const val TIME_MINUTES = "%1\$02d:%2\$02d"
private const val TIME_HOURS = "%1\$d:%2\$02d:%3\$02d"

/** The report's text. [logTail] null: the log could not be read. */
fun composeReport(report: ProblemReport, writtenAt: String, logTail: List<String>?): String = buildString {
    appendLine("FaceShip problem report")
    appendLine("Written: $writtenAt")
    appendLine("Problem: ${report.problem.key}")
    appendLine("Time played: ${formatPlayTime(report.playedMillis, TIME_MINUTES, TIME_HOURS, Locale.ROOT)}")
    appendLine("App version: ${report.appVersion}")
    appendLine("Mods this run:")
    when (val mods = report.mods) {
        ActiveMods.Loading, ActiveMods.Unknown -> appendLine("  (unknown)")
        ActiveMods.None -> appendLine("  (none)")
        is ActiveMods.On -> mods.names.forEachIndexed { i, name -> appendLine("  ${i + 1}. $name") }
    }
    appendLine()
    if (logTail == null) {
        appendLine("game.log could not be read.")
    } else {
        appendLine("Last ${logTail.size} lines of game.log:")
        logTail.forEach(::appendLine)
    }
}
