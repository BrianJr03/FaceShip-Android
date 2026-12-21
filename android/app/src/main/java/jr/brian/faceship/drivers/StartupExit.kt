package jr.brian.faceship.drivers

import android.app.ApplicationExitInfo
import androidx.compose.runtime.Immutable

/** How one of the app's processes ended, as `ActivityManager.getHistoricalProcessExitReasons` has it. */
data class GameExit(
    val processName: String,
    val pid: Int,
    val atMillis: Long,
    /** An `ApplicationExitInfo.REASON_*`. */
    val reason: Int,
    /** The exit code for [ApplicationExitInfo.REASON_EXIT_SELF], the signal for a signaled or native crash. */
    val status: Int,
)

/** Why a start with a custom driver counts as a crash; [key] is what the state record stores. */
enum class StartupCrashKind(val key: String) {
    Crash("crash"),
    NativeCrash("native"),
    NotResponding("anr"),
    InitFailed("init"),
    Signal("signal"),
    ExitCode("exit"),
    ;

    companion object {
        fun ofKey(key: String?): StartupCrashKind? = entries.firstOrNull { it.key == key }
    }
}

/** The last start with [driverId] crashed: the next Play asks before using it again. */
@Immutable
data class DriverStartupCrash(
    val driverId: String,
    val atMillis: Long,
    val kind: StartupCrashKind,
    /** The exit code or signal for [StartupCrashKind.ExitCode] and [StartupCrashKind.Signal]. */
    val status: Int = 0,
)

/** What became of a start that hadn't confirmed yet. */
sealed interface TrialOutcome {
    data class Crashed(val kind: StartupCrashKind, val status: Int) : TrialOutcome

    /** Ended by the player or the system (Back, swipe-away, force stop, low memory, an update): never counts. */
    data object NotCounted : TrialOutcome

    /** No record of that process ending (still running, or the system kept none): nothing changes. */
    data object Unknown : TrialOutcome
}

/** Reads exit records against a start. Only crashes count; anything the player or system did is ignored. */
object StartupExits {
    private const val SIGILL = 4
    private const val SIGTRAP = 5
    private const val SIGABRT = 6
    private const val SIGBUS = 7
    private const val SIGFPE = 8
    private const val SIGSEGV = 11
    private const val SIGSYS = 31

    /** Signals a fault raises. SIGKILL (the app's own kill when the game ends, or the system's) and SIGTERM aren't here. */
    private val FAULT_SIGNALS = setOf(SIGILL, SIGTRAP, SIGABRT, SIGBUS, SIGFPE, SIGSEGV, SIGSYS)

    fun classify(exit: GameExit): TrialOutcome = when (exit.reason) {
        ApplicationExitInfo.REASON_CRASH -> TrialOutcome.Crashed(StartupCrashKind.Crash, exit.status)
        ApplicationExitInfo.REASON_CRASH_NATIVE -> TrialOutcome.Crashed(StartupCrashKind.NativeCrash, exit.status)
        ApplicationExitInfo.REASON_ANR -> TrialOutcome.Crashed(StartupCrashKind.NotResponding, exit.status)
        ApplicationExitInfo.REASON_INITIALIZATION_FAILURE -> TrialOutcome.Crashed(StartupCrashKind.InitFailed, exit.status)
        ApplicationExitInfo.REASON_EXIT_SELF ->
            if (exit.status != 0) TrialOutcome.Crashed(StartupCrashKind.ExitCode, exit.status) else TrialOutcome.NotCounted
        ApplicationExitInfo.REASON_SIGNALED ->
            if (exit.status in FAULT_SIGNALS) TrialOutcome.Crashed(StartupCrashKind.Signal, exit.status) else TrialOutcome.NotCounted
        else -> TrialOutcome.NotCounted
    }

    /**
     * The record of the `:game` process ([gameProcess]) with [pid], started at [startedAtMillis].
     * The pid and the time both have to match, so a reused pid or an older run never counts.
     */
    fun exitOf(exits: List<GameExit>, gameProcess: String, pid: Int, startedAtMillis: Long): GameExit? =
        exits.firstOrNull { it.processName == gameProcess && it.pid == pid && it.atMillis >= startedAtMillis }

    /** How that start ended; [TrialOutcome.Unknown] without a record, which never counts as a crash. */
    fun outcome(exits: List<GameExit>, gameProcess: String, pid: Int, startedAtMillis: Long): TrialOutcome =
        exitOf(exits, gameProcess, pid, startedAtMillis)?.let(::classify) ?: TrialOutcome.Unknown
}
