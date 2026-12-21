package jr.brian.faceship.safemode

/** A file in the game's crash folder: its name and when it was last written. */
data class CrashFile(val name: String, val modifiedMillis: Long)

/** How one of the app's processes ended, as the system recorded it. */
data class ProcessExit(val processName: String, val crashed: Boolean, val atMillis: Long)

/** The last game run crashed; [reportName] is its report, if the game could write one. */
data class LastCrash(val reportName: String?, val atMillis: Long)

/**
 * Whether the run started at [launchedAt] crashed: a crash report written since, or else the
 * game's process ([gameProcess]) ending in a crash since. Nothing when no launch is recorded, so
 * reports from before the app tracked launches never show.
 */
fun lastCrash(
    launchedAt: Long?,
    reports: List<CrashFile>,
    exits: List<ProcessExit>,
    gameProcess: String,
): LastCrash? {
    if (launchedAt == null) return null
    // File times can be whole seconds, and a report can land in the launch's own second.
    val since = launchedAt - launchedAt.mod(MILLIS_PER_SECOND)
    val report = reports
        .filter { isCrashReport(it.name) && it.modifiedMillis >= since }
        .maxByOrNull { it.modifiedMillis }
    if (report != null) return LastCrash(report.name, report.modifiedMillis)
    val exit = exits
        .filter { it.processName == gameProcess && it.crashed && it.atMillis >= launchedAt }
        .maxByOrNull { it.atMillis }
    return exit?.let { LastCrash(reportName = null, atMillis = it.atMillis) }
}

/** The game's report names (crates/hw/src/crash.rs `is_report`): `crash-YYYYMMDD-HHMMSS[-N].txt`. */
fun isCrashReport(name: String): Boolean = REPORT_NAME.matches(name)

private const val MILLIS_PER_SECOND = 1000L
private val REPORT_NAME = Regex("""crash-\d{8}-\d{6}(-\d+)?\.txt""")
