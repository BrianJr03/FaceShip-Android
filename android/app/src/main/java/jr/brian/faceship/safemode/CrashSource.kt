package jr.brian.faceship.safemode

/** A crash report's text, cut to its start when the file is very long. */
data class CrashReport(val name: String, val text: String, val cut: Boolean)

/** Where the game's crash reports and the app's process exits are read from. */
interface CrashSource {
    /** The game's process name, as [ProcessExit.processName] has it. */
    val gameProcess: String

    suspend fun reports(): List<CrashFile>

    suspend fun read(name: String): Result<CrashReport>

    suspend fun exits(): List<ProcessExit>
}
