package jr.brian.faceship.drivers

import android.app.ApplicationExitInfo
import org.junit.Assert.assertEquals
import org.junit.Test

class StartupExitsTest {

    private fun classify(reason: Int, status: Int = 0) =
        StartupExits.classify(GameExit(GAME, PID, 10L, reason, status))

    private fun crashed(kind: StartupCrashKind, status: Int = 0) = TrialOutcome.Crashed(kind, status)

    @Test
    fun `crashes, hangs and failed starts count`() {
        assertEquals(crashed(StartupCrashKind.Crash), classify(ApplicationExitInfo.REASON_CRASH))
        assertEquals(crashed(StartupCrashKind.NativeCrash, SIGSEGV), classify(ApplicationExitInfo.REASON_CRASH_NATIVE, SIGSEGV))
        assertEquals(crashed(StartupCrashKind.NotResponding), classify(ApplicationExitInfo.REASON_ANR))
        assertEquals(crashed(StartupCrashKind.InitFailed), classify(ApplicationExitInfo.REASON_INITIALIZATION_FAILURE))
    }

    @Test
    fun `the game's exit with a nonzero code counts, a clean exit doesn't`() {
        assertEquals(crashed(StartupCrashKind.ExitCode, 1), classify(ApplicationExitInfo.REASON_EXIT_SELF, 1))
        assertEquals(TrialOutcome.NotCounted, classify(ApplicationExitInfo.REASON_EXIT_SELF, 0))
    }

    @Test
    fun `fault signals count, kills don't`() {
        assertEquals(crashed(StartupCrashKind.Signal, SIGABRT), classify(ApplicationExitInfo.REASON_SIGNALED, SIGABRT))
        assertEquals(crashed(StartupCrashKind.Signal, SIGSEGV), classify(ApplicationExitInfo.REASON_SIGNALED, SIGSEGV))
        // Back out of the game: the app kills its own :game process.
        assertEquals(TrialOutcome.NotCounted, classify(ApplicationExitInfo.REASON_SIGNALED, SIGKILL))
        assertEquals(TrialOutcome.NotCounted, classify(ApplicationExitInfo.REASON_SIGNALED, SIGTERM))
    }

    @Test
    fun `what the player or the system did never counts`() {
        listOf(
            ApplicationExitInfo.REASON_USER_REQUESTED,
            ApplicationExitInfo.REASON_USER_STOPPED,
            ApplicationExitInfo.REASON_OTHER,
            ApplicationExitInfo.REASON_LOW_MEMORY,
            ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE,
            ApplicationExitInfo.REASON_DEPENDENCY_DIED,
            ApplicationExitInfo.REASON_PERMISSION_CHANGE,
            ApplicationExitInfo.REASON_UNKNOWN,
        ).forEach { reason -> assertEquals("reason $reason", TrialOutcome.NotCounted, classify(reason)) }
    }

    @Test
    fun `only the game process with the trial's pid since it started is matched`() {
        val exits = listOf(
            GameExit(MAIN, PID, 20L, ApplicationExitInfo.REASON_CRASH, 0),
            GameExit(GAME, PID + 1, 20L, ApplicationExitInfo.REASON_CRASH, 0),
            GameExit(GAME, PID, 5L, ApplicationExitInfo.REASON_CRASH, 0),
        )
        assertEquals(TrialOutcome.Unknown, StartupExits.outcome(exits, GAME, PID, startedAtMillis = 10L))

        val withGame = exits + GameExit(GAME, PID, 12L, ApplicationExitInfo.REASON_USER_REQUESTED, 0)
        assertEquals(TrialOutcome.NotCounted, StartupExits.outcome(withGame, GAME, PID, startedAtMillis = 10L))
    }

    private companion object {
        const val GAME = FakeGameExitSource.GAME_PROCESS
        const val MAIN = "jr.brian.faceship"
        const val PID = 4242
        const val SIGABRT = 6
        const val SIGKILL = 9
        const val SIGSEGV = 11
        const val SIGTERM = 15
    }
}
