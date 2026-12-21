package jr.brian.faceship.drivers

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DriverMigrationTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val dirs by lazy { DriverStoreDirs(File(temp.root, "drivers"), File(temp.root, "state")) }
    private val legacy by lazy { File(temp.root, "external/driver") }
    private val oldCopy by lazy { File(temp.root, "files/driver") }

    @Test
    fun `the external package joins the store and stays where it was`() {
        writePackage(legacy)
        writePackage(oldCopy)

        DriverMigration.migrate(dirs, legacy, oldCopy, nowMillis = 7L)

        val id = DriverMigration.migratedId(dirs)
        assertEquals("mesa-turnip-25-1-0", id)
        assertEquals(listOf(id), DriverStore.list(dirs).map { it.id })
        assertTrue(File(legacy, TURNIP_LIBRARY).isFile)
        assertFalse(oldCopy.exists())
    }

    @Test
    fun `it runs once, so a package added later is not taken in`() {
        DriverMigration.migrate(dirs, legacy, oldCopy, 1L)
        writePackage(legacy)

        DriverMigration.migrate(dirs, legacy, oldCopy, 2L)

        assertNull(DriverMigration.migratedId(dirs))
        assertTrue(DriverStore.list(dirs).isEmpty())
    }

    @Test
    fun `a package that can't be read counts as none`() {
        writePackage(legacy, libraryName = "../escape.so", library = null)

        DriverMigration.migrate(dirs, legacy, oldCopy, 1L)

        assertNull(DriverMigration.migratedId(dirs))
        assertTrue(DriverStore.list(dirs).isEmpty())
    }

    @Test
    fun `the package stays in use unless the system driver was chosen`() {
        val id = "mesa-turnip-25-1-0"
        // Never touched: the old default was the package.
        assertEquals(id, DriverMigration.activeKey(chosen = null, legacyChoice = null, migratedId = id))
        assertEquals(id, DriverMigration.activeKey(chosen = null, legacyChoice = "package", migratedId = id))
        assertEquals(SYSTEM_DRIVER, DriverMigration.activeKey(chosen = null, legacyChoice = "system", migratedId = id))
        // No package to migrate (or settings restored on a new device): the system's.
        assertEquals(SYSTEM_DRIVER, DriverMigration.activeKey(chosen = null, legacyChoice = "package", migratedId = null))
    }

    @Test
    fun `a saved choice wins over the old one, and a bad one is ignored`() {
        assertEquals("other", DriverMigration.activeKey(chosen = "other", legacyChoice = "system", migratedId = "x"))
        assertEquals(SYSTEM_DRIVER, DriverMigration.activeKey(chosen = SYSTEM_DRIVER, legacyChoice = null, migratedId = "x"))
        assertEquals("x", DriverMigration.activeKey(chosen = "../bad", legacyChoice = null, migratedId = "x"))
    }
}
