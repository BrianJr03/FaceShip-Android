package jr.brian.faceship.driver

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DriverLibraryFilesTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val name = "vulkan.ad07xx.so"

    private fun dirs(): Pair<File, File> = temp.newFolder("source") to File(temp.root, "private")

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
    fun installCopiesAndReturnsPrivateLibrary() {
        val (source, private) = dirs()
        File(source, name).writeBytes(byteArrayOf(1, 2, 3))
        val installed = DriverLibraryFiles.install(source, name, private)
        assertNotNull(installed)
        assertEquals(File(private, name), installed)
        assertArrayEquals(byteArrayOf(1, 2, 3), installed!!.readBytes())
    }

    @Test
    fun installRejectsUnsafeNameWithoutWriting() {
        val (source, private) = dirs()
        File(temp.root, "x.so").writeBytes(byteArrayOf(9))
        assertNull(DriverLibraryFiles.install(source, "../x.so", private))
        assertNull(DriverLibraryFiles.install(source, File(temp.root, "x.so").absolutePath, private))
        assertTrue(private.listFiles().isNullOrEmpty())
    }

    @Test
    fun installRejectsLibraryLinkedOutsideTheFolder() {
        val (source, private) = dirs()
        val outside = File(temp.root, "elsewhere.so").apply { writeBytes(byteArrayOf(9)) }
        Files.createSymbolicLink(File(source, name).toPath(), outside.toPath())
        assertNull(DriverLibraryFiles.install(source, name, private))
    }

    @Test
    fun installReturnsNullWhenSourceMissing() {
        val (source, private) = dirs()
        assertNull(DriverLibraryFiles.install(source, name, private))
    }

    @Test
    fun sameSizeOlderLibraryStillReplacesPrivateCopy() {
        val (source, private) = dirs()
        val library = File(source, name)
        library.writeBytes(byteArrayOf(1, 2, 3))
        DriverLibraryFiles.install(source, name, private)
        library.writeBytes(byteArrayOf(4, 5, 6))
        library.setLastModified(0)
        val installed = DriverLibraryFiles.install(source, name, private)
        assertArrayEquals(byteArrayOf(4, 5, 6), installed!!.readBytes())
    }

    @Test
    fun unchangedLibraryIsNotCopiedAgain() {
        val (source, private) = dirs()
        File(source, name).writeBytes(byteArrayOf(1, 2, 3))
        val installed = DriverLibraryFiles.install(source, name, private)!!
        installed.setLastModified(1_000)
        DriverLibraryFiles.install(source, name, private)
        assertEquals(1_000, installed.lastModified())
    }

    @Test
    fun damagedPrivateCopyIsReplacedWhenItsHashIsMissing() {
        val (source, private) = dirs()
        File(source, name).writeBytes(byteArrayOf(1, 2, 3))
        DriverLibraryFiles.install(source, name, private)
        File(private, name).writeBytes(byteArrayOf(0))
        File(private, "$name.sha256").delete()
        assertArrayEquals(byteArrayOf(1, 2, 3), DriverLibraryFiles.install(source, name, private)!!.readBytes())
    }

    @Test
    fun otherFilesInPrivateFolderAreRemoved() {
        val (source, private) = dirs()
        private.mkdirs()
        File(private, "old-driver.so").writeBytes(byteArrayOf(7))
        File(private, "$name.partial").writeBytes(byteArrayOf(7))
        File(source, name).writeBytes(byteArrayOf(1))
        DriverLibraryFiles.install(source, name, private)
        assertEquals(setOf(name, "$name.sha256"), private.list()!!.toSet())
    }

    @Test
    fun sha256MatchesKnownValue() {
        val file = temp.newFile().apply { writeText("abc") }
        assertEquals(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            DriverLibraryFiles.sha256(file),
        )
    }
}
