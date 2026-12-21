package jr.brian.faceship.driver

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DriverLibraryFilesTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val name = "vulkan.ad07xx.so"

    @Test
    fun acceptsPlainLibraryNames() {
        listOf(name, "libvulkan_freedreno.so", "a.so", "turnip-25.1+r2.so").forEach {
            assertTrue(it, DriverLibraryFiles.isPlainLibraryName(it))
        }
    }

    @Test
    fun rejectsNamesThatCouldEscapeOrAreOdd() {
        listOf(
            null, "", ".so", "..", ".", "../x.so", "../../databases/x.so", "/data/x.so", "a/b.so",
            "a\\b.so", ".hidden.so", "driver.txt", "driver.so ", "dri ver.so", "dr\u0000.so",
            "x".repeat(200) + ".so", "drïver.so",
        ).forEach { assertFalse(it.toString(), DriverLibraryFiles.isPlainLibraryName(it)) }
    }

    @Test
    fun insideGivesThePlainNameInTheFolder() {
        val dir = temp.newFolder("pkg")
        assertEquals(File(dir, name), DriverLibraryFiles.inside(dir, name))
        assertNull(DriverLibraryFiles.inside(dir, "../$name"))
    }

    @Test
    fun insideRefusesLibraryLinkedOutsideTheFolder() {
        val dir = temp.newFolder("pkg")
        val outside = File(temp.root, "elsewhere.so").apply { writeBytes(byteArrayOf(9)) }
        Files.createSymbolicLink(File(dir, name).toPath(), outside.toPath())
        assertNull(DriverLibraryFiles.inside(dir, name))
    }
}
