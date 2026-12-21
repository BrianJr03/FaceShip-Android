package jr.brian.faceship.drivers

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class DriverPackageTest {

    @get:Rule
    val temp = TemporaryFolder()

    @Test
    fun `a package reads its name, versions and library`() {
        val dir = writePackage(temp.newFolder("pkg"))

        val pkg = DriverPackage.read(dir)

        assertEquals(DriverMeta("Mesa Turnip 25.1.0", TURNIP_LIBRARY, "25.1.0", "1"), pkg.meta)
        assertEquals(File(dir, TURNIP_LIBRARY), pkg.library)
    }

    @Test
    fun `only plain so file names are library names`() {
        assertTrue(DriverPackage.isPlainLibraryName("libvulkan_freedreno.so"))
        assertTrue(DriverPackage.isPlainLibraryName("vulkan.ad0.so"))
        for (name in listOf("../lib.so", "a/lib.so", "/abs/lib.so", ".so", ".hidden.so", "lib.txt", "lib.so.1", "", "lib so.so", "..\\lib.so")) {
            assertFalse(name, DriverPackage.isPlainLibraryName(name))
        }
    }

    @Test
    fun `a library name that climbs out of the folder is refused`() {
        val dir = temp.newFolder("pkg")
        writePackage(dir, libraryName = "../outside.so", library = null)
        File(temp.root, "outside.so").writeBytes(driverLibrary())

        assertProblem(DriverPackageProblem.BadLibraryName, dir)
    }

    @Test
    fun `a library that links outside the folder is refused`() {
        val dir = temp.newFolder("pkg")
        writePackage(dir, library = null)
        val outside = File(temp.root, "elsewhere.so").apply { writeBytes(driverLibrary()) }
        Files.createSymbolicLink(File(dir, TURNIP_LIBRARY).toPath(), outside.toPath())

        assertNull(DriverPackage.libraryIn(dir, TURNIP_LIBRARY))
        assertProblem(DriverPackageProblem.BadLibraryName, dir)
    }

    @Test
    fun `missing, unreadable or wrong pieces each have their reason`() {
        assertProblem(DriverPackageProblem.NoMeta, temp.newFolder("empty"))
        assertProblem(DriverPackageProblem.NoLibrary, writePackage(temp.newFolder("nolib"), library = null))
        assertProblem(DriverPackageProblem.NotArm64Library, writePackage(temp.newFolder("text"), library = "not elf".toByteArray()))
        val broken = temp.newFolder("broken").also { File(it, "meta.json").writeText("{not json") }
        assertProblem(DriverPackageProblem.UnreadableMeta, broken)
    }

    @Test
    fun `a nameless package is named after its library`() {
        val dir = writePackage(temp.newFolder("pkg"), name = " ", driverVersion = null)

        val meta = DriverPackage.read(dir).meta

        assertEquals(TURNIP_LIBRARY, meta.name)
        assertNull(meta.driverVersion)
    }

    private fun assertProblem(problem: DriverPackageProblem, dir: File) {
        try {
            DriverPackage.read(dir)
            fail("read $dir")
        } catch (e: DriverPackageException) {
            assertEquals(problem, e.problem)
        }
    }
}
