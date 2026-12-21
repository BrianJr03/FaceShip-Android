package jr.brian.faceship.drivers

import android.content.Context
import android.os.Process
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import jr.brian.faceship.settings.GameDriverSetting

/** The store driver a launch hands the game: the folder and library file libadrenotools opens. */
class LaunchDriver(val id: String, val dir: File, val libraryName: String)

/**
 * Picks the driver for each Play in the `:game` process and keeps the startup crash record. A
 * start with a store driver leaves a trial (driver, process, start time) until [confirmStartup]
 * (the game kept running for a while). The main process [resolve]s a trial left over against the
 * system's exit records: only a real crash becomes a [DriverStartupCrash], which makes the next
 * Play ask before using that driver again. Nothing here changes the chosen key and nothing falls
 * back on its own; choosing a driver again clears both records.
 */
object DriverLaunch {
    private const val TRIAL = "startup-trial"
    private const val CRASH = "startup-crash"
    private const val SEPARATOR = "\n"

    /** The dev extra's word for "the custom driver" (the active one, else the first in the store). */
    const val DEV_PACKAGE = "package"

    /** For GameActivity: migrates first, then [prepare]s with the saved choice. Null: the system's driver. */
    @JvmStatic
    fun prepare(context: Context, devExtra: String?, systemThisRun: Boolean): LaunchDriver? {
        val now = System.currentTimeMillis()
        try {
            DriverMigration.migrate(context, now)
        } catch (e: IOException) {
            // Tried again on the next launch; the store as it is still works.
        }
        return prepare(
            DriverStoreDirs.of(context),
            GameDriverSetting.activeKey(context),
            devExtra,
            systemThisRun,
            Process.myPid(),
            now,
        )
    }

    /**
     * The driver for a launch with [activeKey] in force. [systemThisRun] (the player's answer after
     * a crash) uses the system's driver for this run only. A [devExtra] ([SYSTEM_DRIVER],
     * [DEV_PACKAGE] or an id) wins over both. A store driver leaves a trial for [pid].
     */
    fun prepare(
        dirs: DriverStoreDirs,
        activeKey: String,
        devExtra: String?,
        systemThisRun: Boolean,
        pid: Int,
        nowMillis: Long,
    ): LaunchDriver? {
        val forced = when {
            devExtra == null -> null
            devExtra == SYSTEM_DRIVER -> return null
            devExtra == DEV_PACKAGE -> activeKey.takeIf { it != SYSTEM_DRIVER && DriverStore.find(dirs, it) != null }
                ?: DriverStore.list(dirs).firstOrNull()?.id
                ?: return null
            DriverStore.isId(devExtra) -> devExtra
            else -> null
        }
        if (forced == null && systemThisRun) return null
        val id = forced ?: activeKey
        if (id == SYSTEM_DRIVER) return null
        val pkg = DriverStore.find(dirs, id) ?: return null
        try {
            DriverStore.withLock(dirs) { LaunchRecords.writeQuietly(File(dirs.state, TRIAL), Trial(id, pid, nowMillis).text()) }
        } catch (e: IOException) {
            // The run goes on untracked: a crash in it won't ask before the next Play.
        }
        return LaunchDriver(id, pkg.dir, pkg.meta.libraryName)
    }

    /** The game has run long enough with its driver: the start counts as good, and a crash before it no longer does. */
    @JvmStatic
    fun confirmStartup(context: Context) = confirmStartup(DriverStoreDirs.of(context))

    fun confirmStartup(dirs: DriverStoreDirs) {
        val trial = File(dirs.state, TRIAL)
        val id = Trial.parse(LaunchRecords.read(trial))?.driverId
        trial.delete()
        if (id != null && crash(dirs)?.driverId == id) File(dirs.state, CRASH).delete()
    }

    /**
     * Settles a trial an earlier `:game` process left: a crash becomes the crash record, an exit
     * the player or the system caused is forgotten, and with no record of that process ending (it
     * may still be running) the trial stays for a later look. Holds the store's lock, so a new
     * trial the `:game` process writes meanwhile is never deleted with the old one.
     */
    @Throws(IOException::class)
    fun resolve(dirs: DriverStoreDirs, exits: List<GameExit>, gameProcess: String): Unit = DriverStore.withLock(dirs) {
        val file = File(dirs.state, TRIAL)
        val trial = Trial.parse(LaunchRecords.read(file)) ?: return@withLock
        val exit = StartupExits.exitOf(exits, gameProcess, trial.pid, trial.startedAtMillis) ?: return@withLock
        val outcome = StartupExits.classify(exit)
        if (outcome is TrialOutcome.Crashed) {
            val crash = DriverStartupCrash(trial.driverId, exit.atMillis, outcome.kind, outcome.status)
            if (!LaunchRecords.writeQuietly(File(dirs.state, CRASH), crashText(crash))) return@withLock
        }
        file.delete()
    }

    /** The last start with a store driver that crashed, until one starts well or the player chooses again. */
    fun crash(dirs: DriverStoreDirs): DriverStartupCrash? = parseCrash(LaunchRecords.read(File(dirs.state, CRASH)))

    /** A start with a store driver is still unsettled: running, or ended before the system's record of it arrived. */
    fun startPending(dirs: DriverStoreDirs): Boolean = Trial.parse(LaunchRecords.read(File(dirs.state, TRIAL))) != null

    /** The player chose a driver: earlier starts no longer count against any. */
    fun clearRecords(dirs: DriverStoreDirs) {
        File(dirs.state, TRIAL).delete()
        File(dirs.state, CRASH).delete()
    }

    private fun crashText(crash: DriverStartupCrash) =
        listOf(crash.driverId, crash.atMillis, crash.kind.key, crash.status).joinToString(SEPARATOR)

    private fun parseCrash(text: String?): DriverStartupCrash? {
        val lines = text?.lines()?.map { it.trim() } ?: return null
        val id = lines.getOrNull(0)?.takeIf { DriverStore.isId(it) } ?: return null
        val kind = StartupCrashKind.ofKey(lines.getOrNull(2)) ?: return null
        return DriverStartupCrash(
            driverId = id,
            atMillis = lines.getOrNull(1)?.toLongOrNull() ?: 0L,
            kind = kind,
            status = lines.getOrNull(3)?.toIntOrNull() ?: 0,
        )
    }

    /** A start with [driverId] in the `:game` process [pid], not confirmed yet. */
    private data class Trial(val driverId: String, val pid: Int, val startedAtMillis: Long) {
        fun text() = listOf(driverId, startedAtMillis, pid).joinToString(SEPARATOR)

        companion object {
            fun parse(text: String?): Trial? {
                val lines = text?.lines()?.map { it.trim() } ?: return null
                val id = lines.getOrNull(0)?.takeIf { DriverStore.isId(it) } ?: return null
                val at = lines.getOrNull(1)?.toLongOrNull() ?: return null
                val pid = lines.getOrNull(2)?.toIntOrNull() ?: return null
                return Trial(id, pid, at)
            }
        }
    }
}

/** Small text records in the store's state folder, each replaced whole. */
internal object LaunchRecords {
    private const val TMP_SUFFIX = ".tmp"

    fun read(file: File): String? = try {
        if (file.isFile) file.readText() else null
    } catch (e: IOException) {
        null
    }

    @Throws(IOException::class)
    fun write(file: File, text: String) {
        val dir = file.parentFile ?: throw IOException("no folder for $file")
        if (!dir.isDirectory && !dir.mkdirs()) throw IOException("cannot make $dir")
        val tmp = File(dir, file.name + TMP_SUFFIX)
        tmp.writeText(text)
        Files.move(tmp.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
    }

    /** False when it couldn't be written; the launch goes on without the record. */
    fun writeQuietly(file: File, text: String): Boolean = try {
        write(file, text)
        true
    } catch (e: IOException) {
        false
    }
}
