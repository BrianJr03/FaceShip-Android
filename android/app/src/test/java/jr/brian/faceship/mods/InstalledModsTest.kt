package jr.brian.faceship.mods

import jr.brian.faceship.R
import jr.brian.faceship.browse.installLabel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class InstalledModsTest {

    private val installed = InstalledMods(
        folders = listOf("Kaizo!", "Pair 1", "Pair 2", "Luigi", "Galaxy 2.5_ Remix", "Taken"),
        gameBananaIds = mapOf("Kaizo!" to 7L, "Pair 1" to 8L, "Pair 2" to 8L, "Taken" to 99L),
    )

    @Test
    fun `the id saved with the cover wins over the name`() {
        assertEquals(listOf("Kaizo!"), installed.foldersOf(7, "Kaizo Mario Galaxy 2"))
        assertEquals("Kaizo!", installed.updateOf(7, "Kaizo Mario Galaxy 2"))
    }

    @Test
    fun `a mod in several folders updates by its name`() {
        assertEquals(listOf("Pair 1", "Pair 2"), installed.foldersOf(8, "Pair"))
        assertEquals("Pair", installed.updateOf(8, "Pair"))
    }

    @Test
    fun `with no id, the folder an install of the name makes is a match`() {
        assertTrue(installed.has(5, "Luigi"))
        assertTrue(installed.has(6, "Galaxy 2.5: Remix"))
        assertFalse(installed.has(6, "luigi"))
    }

    @Test
    fun `a folder saved with another mod's id is not this one`() {
        assertFalse(installed.has(5, "Taken"))
        assertNull(installed.updateOf(5, "Taken"))
        assertNull(installed.updateOf(5, "Not here"))
    }

    @Test
    fun `folder names match the launcher's`() {
        assertEquals("Galaxy 2.5_ Remix", InstalledMods.folderName("Galaxy 2.5: Remix"))
        assertEquals("Kaizo", InstalledMods.folderName("  ..Kaizo. "))
        assertEquals("mod", InstalledMods.folderName("..."))
        assertEquals("a_b", InstalledMods.folderName("a/b"))
    }

    @Test
    fun `Install says Update for a mod there already, Installed once done`() {
        assertEquals(R.string.details_install, installLabel(installed = false, update = false))
        assertEquals(R.string.details_update, installLabel(installed = false, update = true))
        assertEquals(R.string.details_installed_short, installLabel(installed = true, update = true))
    }
}
