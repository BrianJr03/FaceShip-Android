package jr.brian.faceship.safemode

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * `sb4-recomp/crashes/` in the app's external files folder (the game writes it beside
 * settings.toml), and the system's record of how the `:game` process ended.
 */
class DeviceCrashSource @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : CrashSource {

    override val gameProcess: String = context.packageName + GAME_PROCESS_SUFFIX

    private val dir: File
        get() = File(File(context.getExternalFilesDir(null) ?: context.filesDir, SETTINGS_DIR), CRASHES_DIR)

    override suspend fun reports(): List<CrashFile> = withContext(Dispatchers.IO) {
        dir.listFiles().orEmpty()
            .filter { it.isFile }
            .map { CrashFile(it.name, it.lastModified()) }
    }

    override suspend fun read(name: String): Result<CrashReport> = withContext(Dispatchers.IO) {
        runCatching {
            require(isCrashReport(name)) { "not a crash report: $name" }
            val file = File(dir, name)
            val bytes = file.inputStream().use { it.readNBytes(MAX_REPORT_BYTES) }
            CrashReport(name = name, text = bytes.decodeToString(), cut = file.length() > bytes.size)
        }
    }

    override suspend fun exits(): List<ProcessExit> = withContext(Dispatchers.IO) {
        val manager = context.getSystemService(ActivityManager::class.java) ?: return@withContext emptyList()
        runCatching { manager.getHistoricalProcessExitReasons(context.packageName, 0, MAX_EXITS) }
            .getOrDefault(emptyList())
            .map { ProcessExit(it.processName, it.reason in CRASH_REASONS, it.timestamp) }
    }

    private companion object {
        const val SETTINGS_DIR = "sb4-recomp"
        const val CRASHES_DIR = "crashes"
        const val GAME_PROCESS_SUFFIX = ":game"
        const val MAX_REPORT_BYTES = 512 * 1024
        const val MAX_EXITS = 8

        /** Not the app's own kill when the game finishes, which the system records as signaled. */
        val CRASH_REASONS = setOf(
            ApplicationExitInfo.REASON_CRASH,
            ApplicationExitInfo.REASON_CRASH_NATIVE,
            ApplicationExitInfo.REASON_ANR,
        )
    }
}
