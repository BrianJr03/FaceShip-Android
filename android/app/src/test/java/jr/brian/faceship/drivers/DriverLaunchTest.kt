package jr.brian.faceship.drivers

import android.app.ApplicationExitInfo
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DriverLaunchTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val dirs by lazy { DriverStoreDirs(File(temp.root, "drivers"), File(temp.root, "state")) }
    private val turnip by lazy { DriverStore.import(dirs, writePackage(temp.newFolder("src")), 1L) }

    private fun launch(
        activeKey: String = turnip.id,
        devExtra: String? = null,
        systemThisRun: Boolean = false,
        pid: Int = PID,
        at: Long = 10L,
    ) = DriverLaunch.prepare(dirs, activeKey, devExtra, systemThisRun, pid, at)

    private fun exit(reason: Int, status: Int = 0, pid: Int = PID, at: Long = 13L) =
        GameExit(GAME, pid, at, reason, status)

    private fun resolve(vararg exits: GameExit) = DriverLaunch.resolve(dirs, exits.toList(), GAME)

    @Test
    fun `the active store driver is handed over from private storage`() {
        val driver = launch()

        assertEquals(turnip.id, driver?.id)
        assertEquals(File(dirs.drivers, turnip.id), driver?.dir)
        assertEquals(TURNIP_LIBRARY, driver?.libraryName)
    }

    @Test
    fun `the system key and a missing driver use the system driver`() {
        assertNull(launch(activeKey = SYSTEM_DRIVER))
        assertNull(launch(activeKey = "gone"))
    }

    @Test
    fun `a crash in the trial is recorded and the next launch still uses the driver`() {
        launch()
        resolve(exit(ApplicationExitInfo.REASON_CRASH_NATIVE, status = 11))

        assertEquals(DriverStartupCrash(turnip.id, 13L, StartupCrashKind.NativeCrash, 11), DriverLaunch.crash(dirs))
        // Never a silent switch: only the player's answer picks the system driver.
        assertEquals(turnip.id, launch(pid = PID + 1, at = 20L)?.id)
    }

    @Test
    fun `the game's own exit with an error code counts as a crash`() {
        launch()
        resolve(exit(ApplicationExitInfo.REASON_EXIT_SELF, status = 1))

        assertEquals(StartupCrashKind.ExitCode, DriverLaunch.crash(dirs)?.kind)
        assertEquals(1, DriverLaunch.crash(dirs)?.status)
    }

    @Test
    fun `player and system exits leave no crash and clear the trial`() {
        launch()
        resolve(exit(ApplicationExitInfo.REASON_USER_REQUESTED))
        assertNull(DriverLaunch.crash(dirs))

        // The trial is gone: a crash record for that pid later changes nothing.
        resolve(exit(ApplicationExitInfo.REASON_CRASH))
        assertNull(DriverLaunch.crash(dirs))
    }

    @Test
    fun `without a record of the process ending the trial waits`() {
        launch()
        resolve()
        resolve(exit(ApplicationExitInfo.REASON_CRASH, pid = PID + 7))
        assertNull(DriverLaunch.crash(dirs))

        resolve(exit(ApplicationExitInfo.REASON_CRASH))
        assertEquals(StartupCrashKind.Crash, DriverLaunch.crash(dirs)?.kind)
    }

    @Test
    fun `a record from before the trial started never counts`() {
        launch(at = 100L)
        resolve(exit(ApplicationExitInfo.REASON_CRASH, at = 50L))

        assertNull(DriverLaunch.crash(dirs))
    }

    @Test
    fun `a confirmed start clears the crash for that driver`() {
        launch()
        resolve(exit(ApplicationExitInfo.REASON_ANR))
        assertNotNull(DriverLaunch.crash(dirs))

        launch(pid = PID + 1, at = 20L)
        DriverLaunch.confirmStartup(dirs)

        assertNull(DriverLaunch.crash(dirs))
        // Nothing left to settle.
        resolve(exit(ApplicationExitInfo.REASON_CRASH, pid = PID + 1, at = 30L))
        assertNull(DriverLaunch.crash(dirs))
    }

    @Test
    fun `the system driver this run leaves the crash and writes no trial`() {
        launch()
        resolve(exit(ApplicationExitInfo.REASON_CRASH))
        val crash = DriverLaunch.crash(dirs)

        assertNull(launch(systemThisRun = true, pid = PID + 1, at = 20L))
        resolve(exit(ApplicationExitInfo.REASON_CRASH_NATIVE, pid = PID + 1, at = 23L))

        assertEquals(crash, DriverLaunch.crash(dirs))
    }

    @Test
    fun `choosing again clears both records`() {
        launch()
        resolve(exit(ApplicationExitInfo.REASON_CRASH))
        launch(pid = PID + 1, at = 20L)

        DriverLaunch.clearRecords(dirs)
        resolve(exit(ApplicationExitInfo.REASON_CRASH, pid = PID + 1, at = 23L))

        assertNull(DriverLaunch.crash(dirs))
    }

    @Test
    fun `the dev extra wins over the player's answer`() {
        assertNull(launch(devExtra = SYSTEM_DRIVER))
        assertEquals(turnip.id, launch(devExtra = DriverLaunch.DEV_PACKAGE, systemThisRun = true)?.id)
        assertEquals(turnip.id, launch(activeKey = SYSTEM_DRIVER, devExtra = DriverLaunch.DEV_PACKAGE)?.id)
        assertEquals(turnip.id, launch(activeKey = SYSTEM_DRIVER, devExtra = turnip.id)?.id)
    }

    @Test
    fun `package as the dev extra with an empty store is the system driver`() {
        assertNull(DriverLaunch.prepare(dirs, SYSTEM_DRIVER, DriverLaunch.DEV_PACKAGE, false, PID, 10L))
    }

    private companion object {
        const val GAME = FakeGameExitSource.GAME_PROCESS
        const val PID = 4242
    }
}
