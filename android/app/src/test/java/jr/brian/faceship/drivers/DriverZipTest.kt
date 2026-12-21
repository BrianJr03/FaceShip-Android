package jr.brian.faceship.drivers

import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipInputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DriverZipTest {

    @get:Rule
    val temp = TemporaryFolder()

    private fun unpack(zip: ByteArray, limits: DriverZipLimits = DriverZipLimits()): File {
        val dir = File(temp.root, "out")
        DriverZip.unpack({ zip.inputStream() }, dir, limits)
        return dir
    }

    private fun assertProblem(problem: DriverPackageProblem, zip: ByteArray, limits: DriverZipLimits = DriverZipLimits()) {
        try {
            unpack(zip, limits)
            fail("expected $problem")
        } catch (e: DriverPackageException) {
            assertEquals(e.message, problem, e.problem)
        }
    }

    @Test
    fun `a package at the zip's root unpacks to meta json and its library`() {
        val library = driverLibrary(padding = 3)

        val dir = unpack(driverZip(library = library))

        assertArrayEquals(library, File(dir, TURNIP_LIBRARY).readBytes())
        assertEquals(setOf("meta.json", TURNIP_LIBRARY), dir.list()!!.toSet())
        assertEquals("Mesa Turnip 25.1.0", DriverPackage.read(dir).meta.name)
    }

    @Test
    fun `a package inside one top-level folder unpacks the same`() {
        val zip = zipOf(
            "turnip-25.1.0/" to ByteArray(0),
            "turnip-25.1.0/$TURNIP_LIBRARY" to driverLibrary(),
            "turnip-25.1.0/meta.json" to metaJson(),
            "turnip-25.1.0/README.md" to "notes".toByteArray(),
            "__MACOSX/turnip-25.1.0/._meta.json" to "resource fork".toByteArray(),
        )

        val dir = unpack(zip)

        assertEquals(setOf("meta.json", TURNIP_LIBRARY), dir.list()!!.toSet())
        DriverPackage.read(dir)
    }

    @Test
    fun `other entries are ignored and never written`() {
        val zip = zipOf("meta.json" to metaJson(), TURNIP_LIBRARY to driverLibrary(), "libother.so" to driverLibrary(1))

        val dir = unpack(zip)

        assertFalse(File(dir, "libother.so").exists())
    }

    @Test
    fun `the root's meta json wins over a folder's`() {
        val zip = zipOf(
            "meta.json" to metaJson(name = "Root"),
            TURNIP_LIBRARY to driverLibrary(),
            "extra/meta.json" to metaJson(name = "Nested"),
        )

        val found = DriverZip.findMeta(ZipInputStream(zip.inputStream()))

        assertEquals("", found.prefix)
    }

    @Test
    fun `meta json in two folders is several packages`() {
        val zip = zipOf("a/meta.json" to metaJson(), "a/$TURNIP_LIBRARY" to driverLibrary(), "b/meta.json" to metaJson())

        assertProblem(DriverPackageProblem.SeveralPackages, zip)
    }

    @Test
    fun `meta json two folders deep is not found`() {
        assertProblem(DriverPackageProblem.NoMeta, zipOf("a/b/meta.json" to metaJson(), "a/b/$TURNIP_LIBRARY" to driverLibrary()))
    }

    @Test
    fun `a zip without meta json is refused`() {
        assertProblem(DriverPackageProblem.NoMeta, zipOf(TURNIP_LIBRARY to driverLibrary()))
    }

    @Test
    fun `a file that isn't a zip is refused`() {
        assertProblem(DriverPackageProblem.NotAZip, "just some text, not a zip".toByteArray())
        assertProblem(DriverPackageProblem.NotAZip, ByteArray(0))
    }

    @Test
    fun `a library meta json names but the zip lacks is refused`() {
        assertProblem(DriverPackageProblem.NoLibrary, zipOf("meta.json" to metaJson(), "libelse.so" to driverLibrary()))
    }

    @Test
    fun `a library only in another folder is not taken`() {
        val zip = zipOf("pkg/meta.json" to metaJson(), TURNIP_LIBRARY to driverLibrary())

        assertProblem(DriverPackageProblem.NoLibrary, zip)
    }

    @Test
    fun `a library name with a path in meta json is refused`() {
        val zip = zipOf("meta.json" to metaJson(libraryName = "../$TURNIP_LIBRARY"), TURNIP_LIBRARY to driverLibrary())

        assertProblem(DriverPackageProblem.BadLibraryName, zip)
    }

    @Test
    fun `unreadable meta json is refused`() {
        assertProblem(DriverPackageProblem.UnreadableMeta, zipOf("meta.json" to "{ not json".toByteArray()))
    }

    @Test
    fun `meta json over its cap is refused`() {
        val limits = DriverZipLimits(metaBytes = 16)

        assertProblem(DriverPackageProblem.UnreadableMeta, driverZip(), limits)
    }

    @Test
    fun `zip-slip and absolute entries are refused before anything is written`() {
        listOf("../$TURNIP_LIBRARY", "pkg/../../evil.so", "/meta.json", "C:/meta.json", "pkg\\..\\evil.so").forEach { name ->
            assertProblem(DriverPackageProblem.UnsafePath, zipOf(name to driverLibrary(), "meta.json" to metaJson()))
            assertFalse(name, File(temp.root, "out").exists())
        }
    }

    @Test
    fun `a name used twice is refused`() {
        val zip = zipOf("meta.json" to metaJson(), "$TURNIP_LIBRARY/" to ByteArray(0), TURNIP_LIBRARY to driverLibrary())

        assertProblem(DriverPackageProblem.UnsafePath, zip)
    }

    @Test
    fun `a library over the cap is refused by the bytes actually read`() {
        val limits = DriverZipLimits(libraryBytes = driverLibrary().size.toLong())

        assertProblem(DriverPackageProblem.TooLarge, driverZip(library = driverLibrary(padding = 1)), limits)
        unpack(driverZip(library = driverLibrary()), limits)
    }

    @Test
    fun `too many entries are refused`() {
        val entries = (1..5).map { "junk$it.txt" to ByteArray(1) }.toTypedArray()

        assertProblem(DriverPackageProblem.TooLarge, zipOf("meta.json" to metaJson(), *entries), DriverZipLimits(entries = 5))
    }

    @Test
    fun `a pass stops once it has inflated too much`() {
        val zip = zipOf("meta.json" to metaJson(), "filler.bin" to ByteArray(4096), TURNIP_LIBRARY to driverLibrary())

        assertProblem(DriverPackageProblem.TooLarge, zip, DriverZipLimits(passBytes = 2048))
    }

    @Test
    fun `copyLibrary takes only the entry at its path`() {
        val library = driverLibrary(padding = 9)
        val zip = zipOf("a/$TURNIP_LIBRARY" to driverLibrary(), "b/$TURNIP_LIBRARY" to library)
        val out = ByteArrayOutputStream()

        DriverZip.copyLibrary(ZipInputStream(zip.inputStream()), "b/$TURNIP_LIBRARY", out)

        assertArrayEquals(library, out.toByteArray())
    }

    @Test
    fun `safe names are plain relative paths`() {
        assertTrue(DriverZip.isSafe("turnip/meta.json"))
        assertTrue(DriverZip.isSafe("a..b/lib.so"))
        assertFalse(DriverZip.isSafe(""))
        assertFalse(DriverZip.isSafe("a/../b"))
        assertFalse(DriverZip.isSafe("a\u0000b"))
    }
}
