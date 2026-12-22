package jr.brian.faceship.game

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Synthetic ELF bytes only: no real game library is ever read. */
class LibraryFeaturesTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val library: File get() = File(temp.root, "game/libmain.so")
    private val marker: File get() = File(temp.root, "game/feature-cheats-checked")

    private fun write(symbols: List<TestSymbol>): File = library.apply {
        parentFile?.mkdirs()
        writeBytes(syntheticElf(symbols))
    }

    private fun cheats(): Boolean? = LibraryFeatures.exports(library, LibraryFeatures.CHEATS_SYMBOL, marker)

    @Test
    fun `a library with the symbol runs cheats and one without does not`() {
        write(GAME_SYMBOLS + TestSymbol(LibraryFeatures.CHEATS_SYMBOL))
        assertEquals(true, cheats())
        marker.delete()
        write(GAME_SYMBOLS)
        assertEquals(false, cheats())
    }

    @Test
    fun `an imported symbol of the same name does not count`() {
        write(GAME_SYMBOLS + TestSymbol(LibraryFeatures.CHEATS_SYMBOL, defined = false))
        assertEquals(false, cheats())
    }

    @Test
    fun `the answer is remembered for the same file, both ways`() {
        // A same-length name keeps the size, so path, size and time stay the same below.
        write(GAME_SYMBOLS + TestSymbol(LibraryFeatures.CHEATS_SYMBOL.dropLast(1) + "z"))
        assertEquals(false, cheats())
        assertTrue(marker.isFile)
        val time = library.lastModified()
        library.writeBytes(syntheticElf(GAME_SYMBOLS + TestSymbol(LibraryFeatures.CHEATS_SYMBOL)))
        library.setLastModified(time)
        assertEquals("only the marker answers", false, cheats())
        marker.delete()
        assertEquals(true, cheats())
        library.writeBytes(syntheticElf(GAME_SYMBOLS + TestSymbol(LibraryFeatures.CHEATS_SYMBOL.dropLast(1) + "z")))
        library.setLastModified(time)
        assertEquals(true, cheats())
    }

    @Test
    fun `a new library is read again`() {
        write(GAME_SYMBOLS)
        assertEquals(false, cheats())
        write(GAME_SYMBOLS + TestSymbol(LibraryFeatures.CHEATS_SYMBOL))
        assertEquals(true, cheats())
    }

    @Test
    fun `a library that can't be read is unknown and not remembered`() {
        assertNull(cheats())
        assertFalse(marker.exists())
    }
}
