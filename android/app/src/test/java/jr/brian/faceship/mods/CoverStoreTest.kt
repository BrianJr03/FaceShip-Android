package jr.brian.faceship.mods

import coil3.filePath
import coil3.toUri
import java.io.File
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class CoverStoreTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val dir by lazy { File(temp.root, "covers") }
    private val store by lazy { CoverStore(dir) }

    @Test
    fun `a saved cover is a file URL with the GameBanana id beside it`() {
        store.save("Kaizo", 42, IMAGE)

        val file = File(dir, "Kaizo.jpg")
        assertEquals("file://" + file.absolutePath + "?v=" + file.lastModified(), store.cover("Kaizo"))
        assertEquals(file.absolutePath, store.cover("Kaizo")!!.toUri().filePath)
        assertArrayEquals(IMAGE, File(dir, "Kaizo.jpg").readBytes())
        assertEquals(42L, store.modId("Kaizo"))
        assertFalse(store.needsLookup("Kaizo"))
    }

    @Test
    fun `a cover saved again by an update is a new image cache key`() {
        store.save("Kaizo", 42, IMAGE)
        val before = store.cover("Kaizo")
        File(dir, "Kaizo.jpg").setLastModified(0)
        val old = store.cover("Kaizo")

        store.save("Kaizo", 42, byteArrayOf(4, 5, 6))

        assertNotEquals(old, store.cover("Kaizo"))
        assertEquals(before!!.substringBefore('?'), store.cover("Kaizo")!!.substringBefore('?'))
    }

    @Test
    fun `a lookup that found nothing has no cover and is not repeated`() {
        assertTrue(store.needsLookup("Mystery"))

        store.save("Mystery", null, null)

        assertNull(store.cover("Mystery"))
        assertNull(store.modId("Mystery"))
        assertFalse(store.needsLookup("Mystery"))
    }

    @Test
    fun `prune deletes the covers of mods no longer installed`() {
        store.save("kept", 1, IMAGE)
        store.save("deleted", 2, IMAGE)
        store.save("deleted.v2", 3, IMAGE)

        store.prune(listOf("kept"))

        assertEquals(setOf("kept.jpg", "kept.json"), dir.list()!!.toSet())
    }

    @Test
    fun `names that could leave the covers folder are skipped`() {
        store.save("../escape", 1, IMAGE)
        store.save("..", 1, IMAGE)

        assertFalse(dir.exists() && dir.list()!!.isNotEmpty())
        assertFalse(File(temp.root, "escape.jpg").exists())
        assertFalse(store.needsLookup("../escape"))
    }

    private companion object {
        val IMAGE = byteArrayOf(1, 2, 3)
    }
}
