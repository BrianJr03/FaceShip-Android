package jr.brian.faceship.themeart

import java.io.File
import javax.imageio.ImageIO
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ThemeArtFilesTest {

    @get:Rule
    val temp = TemporaryFolder()

    @Test
    fun `the PNG keeps every pixel and its transparency`() {
        val rgba = byteArrayOf(
            255.toByte(), 0, 0, 255.toByte(), 0, 255.toByte(), 0, 128.toByte(),
            0, 0, 255.toByte(), 0, 10, 20, 30, 255.toByte(),
        )
        val file = File(temp.root, "x.png")
        PngWriter.write(file, ArtPixels(2, 2, rgba))

        val image = ImageIO.read(file)
        assertEquals(2, image.width)
        assertEquals(0xFFFF0000.toInt(), image.getRGB(0, 0))
        assertEquals(0x8000FF00.toInt(), image.getRGB(1, 0))
        assertEquals(0, image.getRGB(0, 1) ushr 24)
        assertEquals(0xFF0A141E.toInt(), image.getRGB(1, 1))
    }

    @Test
    fun `the bridge's bytes lead with the size`() {
        val pixels = parsePixels(byteArrayOf(0, 0, 0, 1, 0, 0, 0, 2, 1, 2, 3, 4, 5, 6, 7, 8))!!
        assertEquals(1, pixels.width)
        assertEquals(2, pixels.height)
        assertNull(parsePixels(byteArrayOf(0, 0, 0, 2, 0, 0, 0, 2, 1, 2, 3, 4)))
        assertNull(parsePixels(byteArrayOf(0, 0, 0)))
    }

    @Test
    fun `art json naming a folder outside the cache is ignored`() {
        val home = File(temp.root, "theme-art")
        val store = ThemeArtStore(home)
        val outside = File(temp.root, "outside.png").apply { writeText("x") }
        File(home, "v1").mkdirs()
        File(home, "v1/art.json").writeText("""{"key":"k","dir":"..","pieces":{"logo":"${outside.name}"}}""")
        assertNull(store.load())

        store.clear()
        assertTrue(outside.isFile)
    }
}
