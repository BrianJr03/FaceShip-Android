package jr.brian.faceship.settings

import java.io.File
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class DeviceGameDataRepositoryTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val dispatcher = UnconfinedTestDispatcher()

    private val home: File by lazy {
        File(temp.root, "storage/emulated/0/Android/data/jr.brian.faceship/files").apply { mkdirs() }
    }

    private fun repository() = DeviceGameDataRepository({ home }, dispatcher, { "content://test/${it.name}" })

    private fun write(path: String, text: String = "x"): File =
        File(home, path).apply {
            parentFile?.mkdirs()
            writeText(text)
        }

    private suspend fun status() = repository().status().getOrThrow()

    @Test
    fun `an empty folder has nothing and shows readable paths`() = runTest(dispatcher) {
        val status = status()

        assertEquals(GameFolder(false, "Android/data/jr.brian.faceship/files/extracted"), status.gameFiles)
        assertEquals(DriverPackageStatus.None, status.driver)
        assertEquals("Android/data/jr.brian.faceship/files/driver", status.driverPath)
        assertEquals(HdPackStatus(false, "Android/data/jr.brian.faceship/files/hd/pack", 0), status.hdPack)
        assertTrue(status.crashReports.isEmpty())
    }

    @Test
    fun `game files are found by the disc's main dol`() = runTest(dispatcher) {
        write("extracted/sys/main.dol")

        assertTrue(status().gameFiles.present)
    }

    @Test
    fun `a driver package shows its name and versions`() = runTest(dispatcher) {
        write("driver/libvulkan_freedreno.so")
        write(
            "driver/meta.json",
            """{"name":"Mesa Turnip 25.1.0","driverVersion":"25.1.0","packageVersion":"1","libraryName":"libvulkan_freedreno.so"}""",
        )

        assertEquals(DriverPackageStatus.Installed("Mesa Turnip 25.1.0", "25.1.0", "1"), status().driver)
    }

    @Test
    fun `a package without its library or with broken json is unreadable`() = runTest(dispatcher) {
        write("driver/meta.json", """{"name":"X","libraryName":"missing.so"}""")
        assertEquals(DriverPackageStatus.Unreadable, status().driver)

        write("driver/meta.json", "{not json")
        assertEquals(DriverPackageStatus.Unreadable, status().driver)
    }

    @Test
    fun `the hd pack counts once it has its manifest, with everything in it`() = runTest(dispatcher) {
        write("hd/pack/textures/a.dds", "12345")
        assertFalse(status().hdPack.present)

        write("hd/pack/pack.toml", "123")
        val pack = status().hdPack
        assertTrue(pack.present)
        assertEquals(8L, pack.sizeBytes)
    }

    @Test
    fun `crash reports list newest first and skip other files`() = runTest(dispatcher) {
        write("sb4-recomp/crashes/crash-20261220-100000.txt").setLastModified(1_000_000L)
        write("sb4-recomp/crashes/crash-20261221-100000.txt").setLastModified(2_000_000L)
        write("sb4-recomp/crashes/notes.txt")

        assertEquals(
            listOf("crash-20261221-100000.txt", "crash-20261220-100000.txt"),
            status().crashReports.map { it.name },
        )
    }

    @Test
    fun `delete removes only a crash report`() = runTest(dispatcher) {
        val report = write("sb4-recomp/crashes/crash-20261221-100000.txt")
        val settings = write("sb4-recomp/settings.toml")

        assertTrue(repository().deleteCrashReport(report.name).isSuccess)
        assertFalse(report.exists())
        assertTrue(repository().deleteCrashReport("../settings.toml").isFailure)
        assertTrue(settings.exists())
    }

    @Test
    fun `share gives the report's content uri`() = runTest(dispatcher) {
        write("sb4-recomp/crashes/crash-20261221-100000.txt")

        assertEquals(
            ShareTarget("content://test/crash-20261221-100000.txt", "text/plain"),
            repository().shareCrashReport("crash-20261221-100000.txt").getOrThrow(),
        )
        assertTrue(repository().shareCrashReport("crash-20261222-100000.txt").isFailure)
    }

    @Test
    fun `game files are walked only once the marker is there, and change as files land`() = runTest(dispatcher) {
        write("extracted/files/a.arc", "12345")
        val before = repository().gameFiles().getOrThrow()
        assertEquals(GameFolder(false, "Android/data/jr.brian.faceship/files/extracted"), before.folder)
        assertEquals(null, before.contents)

        write("extracted/sys/main.dol", "123")
        val landed = repository().gameFiles().getOrThrow()
        assertTrue(landed.folder.present)
        assertEquals(2, landed.contents?.files)
        assertEquals(8L, landed.contents?.bytes)

        write("extracted/files/b.arc", "1")
        assertTrue(repository().gameFiles().getOrThrow().contents != landed.contents)
    }

    @Test
    fun `a dev scratch folder is read instead, and only by a plain name`() = runTest(dispatcher) {
        write("scratch/sys/main.dol")

        val scratch = repository().gameFiles("scratch").getOrThrow()
        assertEquals(GameFolder(true, "Android/data/jr.brian.faceship/files/scratch"), scratch.folder)
        assertTrue(repository().gameFiles("../files").isFailure)
        assertTrue(repository().gameFiles("a/b").isFailure)
    }
}
