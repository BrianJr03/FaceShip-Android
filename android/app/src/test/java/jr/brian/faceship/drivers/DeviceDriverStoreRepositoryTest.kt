package jr.brian.faceship.drivers

import android.app.ApplicationExitInfo
import java.io.File
import java.io.FileNotFoundException
import jr.brian.faceship.settings.FakeSharedPreferences
import jr.brian.faceship.settings.PrefsSettingsRepository
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class DeviceDriverStoreRepositoryTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()
    private val dirs by lazy { DriverStoreDirs(File(temp.root, "drivers"), File(temp.root, "state")) }
    private val legacy by lazy { File(temp.root, "external/driver") }
    private val exits = FakeGameExitSource()
    private var gpu = GpuProbe { null }
    private val zipStaging by lazy { File(temp.root, "no-backup/driver-zip") }
    private val documents = mutableMapOf<String, ByteArray>()

    private fun repository() = DeviceDriverStoreRepository(
        dirs = dirs,
        legacyDir = { legacy },
        oldCopy = File(temp.root, "files/driver"),
        zipStaging = zipStaging,
        openDocument = { uri -> documents[uri]?.inputStream() ?: throw FileNotFoundException(uri) },
        settings = PrefsSettingsRepository(lazyOf(prefs), dispatcher),
        exits = exits,
        gpu = gpu,
        io = dispatcher,
        clock = { 5L },
    )

    @Test
    fun `the Thor's installed package keeps working with no action`() = runTest(dispatcher) {
        writePackage(legacy)

        val state = repository().state().getOrThrow()

        assertEquals("mesa-turnip-25-1-0", state.inUse?.id)
        assertEquals(state.drivers, listOf(state.inUse))
        // Nothing written to settings: the game process derives the same key.
        assertNull(prefs.getString("active_driver", null))
    }

    @Test
    fun `a player who chose the system driver keeps it after the migration`() = runTest(dispatcher) {
        prefs.edit().putString("driver", "system").commit()
        writePackage(legacy)

        val state = repository().state().getOrThrow()

        assertEquals(ActiveDriver.System, state.active)
        assertEquals(1, state.drivers.size)
    }

    @Test
    fun `the state names the system GPU driver`() = runTest(dispatcher) {
        val thor = SystemGpu(vendor = "Qualcomm", renderer = "Adreno (TM) 740")
        gpu = GpuProbe { thor }

        assertEquals(thor, repository().state().getOrThrow().systemGpu)
    }

    @Test
    fun `with nothing to migrate the system driver is the default`() = runTest(dispatcher) {
        val state = repository().state().getOrThrow()

        assertEquals(DriverStoreState(), state)
    }

    @Test
    fun `a restored choice whose driver isn't here falls back to the system driver`() = runTest(dispatcher) {
        prefs.edit().putString("active_driver", "mesa-turnip-25-1-0").commit()

        val state = repository().state().getOrThrow()

        assertEquals(ActiveDriver.Missing("mesa-turnip-25-1-0"), state.active)
        assertNull(state.inUse)
        assertNull(DriverLaunch.prepare(dirs, "mesa-turnip-25-1-0", null, systemThisRun = false, pid = 1, nowMillis = 1L))
    }

    @Test
    fun `a crashed start shows in the state and choosing again clears it`() = runTest(dispatcher) {
        writePackage(legacy)
        val repository = repository()
        val id = repository.state().getOrThrow().inUse!!.id
        DriverLaunch.prepare(dirs, id, null, systemThisRun = false, pid = 42, nowMillis = 10L)
        // Running, or ended before the system's record arrived: not settled yet.
        val pending = repository.state().getOrThrow()
        assertTrue(pending.startPending)
        assertNull(pending.crash)

        exits.records += GameExit(exits.gameProcess, pid = 42, atMillis = 13L, reason = ApplicationExitInfo.REASON_CRASH_NATIVE, status = 11)

        val crashed = repository.state().getOrThrow()
        assertFalse(crashed.startPending)
        assertEquals(DriverStartupCrash(id, 13L, StartupCrashKind.NativeCrash, 11), crashed.crash)
        assertEquals(id, crashed.crashedWith?.id)
        // The choice itself is not changed by the crash.
        assertEquals(id, crashed.inUse?.id)

        assertTrue(repository.select(id).isSuccess)
        val chosen = repository.state().getOrThrow()
        assertNull(chosen.crash)
        assertEquals(id, chosen.inUse?.id)
        assertEquals(id, prefs.getString("active_driver", null))
    }

    @Test
    fun `a swipe-away or force stop early on leaves no crash`() = runTest(dispatcher) {
        writePackage(legacy)
        val repository = repository()
        val id = repository.state().getOrThrow().inUse!!.id
        DriverLaunch.prepare(dirs, id, null, systemThisRun = false, pid = 42, nowMillis = 10L)
        exits.records += GameExit(exits.gameProcess, pid = 42, atMillis = 12L, reason = ApplicationExitInfo.REASON_USER_REQUESTED, status = 0)

        val state = repository.state().getOrThrow()
        assertNull(state.crash)
        assertEquals(id, state.inUse?.id)
        assertEquals(id, DriverLaunch.prepare(dirs, id, null, systemThisRun = false, pid = 43, nowMillis = 20L)?.id)
    }

    @Test
    fun `only the system key or a stored driver can be selected`() = runTest(dispatcher) {
        val repository = repository()

        assertTrue(repository.select("nope").isFailure)
        assertTrue(repository.select(SYSTEM_DRIVER).isSuccess)
        assertEquals(SYSTEM_DRIVER, prefs.getString("active_driver", null))
    }

    @Test
    fun `removing the active driver chooses the system driver`() = runTest(dispatcher) {
        writePackage(legacy)
        val repository = repository()
        val id = repository.state().getOrThrow().inUse!!.id

        assertTrue(repository.remove(id).isSuccess)

        val state = repository.state().getOrThrow()
        assertEquals(ActiveDriver.System, state.active)
        assertTrue(state.drivers.isEmpty())
    }

    @Test
    fun `the folder package can be taken in and selected later`() = runTest(dispatcher) {
        val repository = repository()
        repository.state()
        writePackage(legacy)

        val driver = repository.useFolderPackage().getOrThrow()

        assertEquals(driver, repository.state().getOrThrow().inUse)
    }

    @Test
    fun `a picked driver zip is imported, selected, and its staging is cleared`() = runTest(dispatcher) {
        documents[ZIP_URI] = driverZip(folder = "turnip/")
        val repository = repository()

        val driver = repository.useZipPackage(ZIP_URI).getOrThrow()

        assertEquals("Mesa Turnip 25.1.0", driver.name)
        assertEquals(driver, repository.state().getOrThrow().inUse)
        assertEquals(driver.id, prefs.getString("active_driver", null))
        assertFalse(zipStaging.exists())
    }

    @Test
    fun `the same zip twice selects the driver already stored`() = runTest(dispatcher) {
        documents[ZIP_URI] = driverZip()
        documents[OTHER_URI] = driverZip(name = "Renamed copy")
        val repository = repository()
        val first = repository.useZipPackage(ZIP_URI).getOrThrow()
        repository.select(SYSTEM_DRIVER)

        val again = repository.useZipPackage(OTHER_URI).getOrThrow()

        assertEquals(first, again)
        val state = repository.state().getOrThrow()
        assertEquals(listOf(first), state.drivers)
        assertEquals(first, state.inUse)
    }

    @Test
    fun `a refused zip says why, keeps the choice, and leaves nothing behind`() = runTest(dispatcher) {
        documents[ZIP_URI] = zipOf("meta.json" to metaJson(), TURNIP_LIBRARY to "/system/lib64/libvulkan.so".toByteArray())
        val repository = repository()

        val error = repository.useZipPackage(ZIP_URI).exceptionOrNull()

        assertEquals(DriverPackageProblem.NotArm64Library, (error as DriverPackageException).problem)
        val state = repository.state().getOrThrow()
        assertEquals(ActiveDriver.System, state.active)
        assertTrue(state.drivers.isEmpty())
        assertFalse(zipStaging.exists())
        assertTrue(dirs.drivers.listFiles().orEmpty().isEmpty())
    }

    @Test
    fun `a document that can't be opened fails without a package problem`() = runTest(dispatcher) {
        val error = repository().useZipPackage("content://gone").exceptionOrNull()

        assertTrue(error is FileNotFoundException)
        assertFalse(zipStaging.exists())
    }

    @Test
    fun `leftovers from an import that died are cleared by the next one`() = runTest(dispatcher) {
        File(zipStaging, "dead/meta.json").apply { parentFile!!.mkdirs() }.writeText("{}")
        documents[ZIP_URI] = driverZip()

        repository().useZipPackage(ZIP_URI).getOrThrow()

        assertFalse(zipStaging.exists())
    }

    private companion object {
        const val ZIP_URI = "content://picked/turnip.zip"
        const val OTHER_URI = "content://picked/turnip-copy.zip"
    }
}
