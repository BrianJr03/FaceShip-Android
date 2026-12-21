package jr.brian.faceship.drivers

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DriverStoreTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val dirs by lazy { DriverStoreDirs(File(temp.root, "drivers"), File(temp.root, "state")) }

    @Test
    fun `an import copies the package under a slug of its name`() {
        val source = writePackage(temp.newFolder("src"))

        val driver = DriverStore.import(dirs, source, nowMillis = 42L)

        assertEquals("mesa-turnip-25-1-0", driver.id)
        assertEquals("Mesa Turnip 25.1.0", driver.name)
        assertEquals(42L, driver.importedAtMillis)
        assertEquals(64, driver.sha256.length)
        val copy = File(File(dirs.drivers, driver.id), TURNIP_LIBRARY)
        assertTrue(copy.readBytes().contentEquals(File(source, TURNIP_LIBRARY).readBytes()))
        assertEquals(listOf(driver), DriverStore.list(dirs))
    }

    @Test
    fun `the same library twice is one driver`() {
        val first = DriverStore.import(dirs, writePackage(temp.newFolder("a")), 1L)
        val again = DriverStore.import(dirs, writePackage(temp.newFolder("b"), name = "Renamed"), 2L)

        assertEquals(first, again)
        assertEquals(1, DriverStore.list(dirs).size)
    }

    @Test
    fun `a different library with the same name gets its own id`() {
        val first = DriverStore.import(dirs, writePackage(temp.newFolder("a")), 1L)
        val second = DriverStore.import(dirs, writePackage(temp.newFolder("b"), library = driverLibrary(padding = 8)), 2L)

        assertEquals("mesa-turnip-25-1-0-2", second.id)
        assertNotEquals(first.sha256, second.sha256)
        assertEquals(listOf(first.id, second.id), DriverStore.list(dirs).map { it.id })
    }

    @Test
    fun `a bad package is not imported and leaves nothing behind`() {
        val source = writePackage(temp.newFolder("src"), library = "text".toByteArray())

        val result = runCatching { DriverStore.import(dirs, source, 1L) }

        assertTrue(result.exceptionOrNull() is DriverPackageException)
        assertTrue(DriverStore.list(dirs).isEmpty())
        assertTrue(dirs.drivers.listFiles().orEmpty().isEmpty())
    }

    @Test
    fun `half-made and broken folders are not listed and leftovers are cleared on the next import`() {
        File(dirs.drivers, ".import-dead").mkdirs()
        writePackage(File(dirs.drivers, "no-entry"))
        File(dirs.drivers, "Not An Id").mkdirs()

        assertTrue(DriverStore.list(dirs).isEmpty())
        DriverStore.import(dirs, writePackage(temp.newFolder("src")), 1L)
        assertFalse(File(dirs.drivers, ".import-dead").exists())
    }

    @Test
    fun `remove takes the driver out`() {
        val driver = DriverStore.import(dirs, writePackage(temp.newFolder("src")), 1L)

        assertTrue(DriverStore.remove(dirs, driver.id))
        assertFalse(DriverStore.remove(dirs, driver.id))
        assertNull(DriverStore.find(dirs, driver.id))
    }

    @Test
    fun `slugs are ids and never the system key`() {
        assertEquals("mesa-turnip-25-1-0", DriverStore.slug("  Mesa Turnip 25.1.0!! "))
        assertEquals("driver", DriverStore.slug("***"))
        assertEquals("system-driver", DriverStore.slug("System"))
        assertTrue(DriverStore.isId(DriverStore.slug("x".repeat(200))))
        assertFalse(DriverStore.isId(SYSTEM_DRIVER))
        assertFalse(DriverStore.isId("../x"))
        assertFalse(DriverStore.isId(".import-1"))
    }
}
