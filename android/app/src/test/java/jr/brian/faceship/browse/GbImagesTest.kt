package jr.brian.faceship.browse

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GbImagesTest {

    @Test
    fun `allows GameBanana's image host over https`() {
        val url = "https://images.gamebanana.com/img/ss/mods/530-90_abc.jpg"
        assertEquals(url, GbImages.allowed(url))
    }

    @Test
    fun `refuses other hosts, plain http and junk`() {
        assertNull(GbImages.allowed("http://images.gamebanana.com/a.jpg"))
        assertNull(GbImages.allowed("https://images.gamebanana.com.evil.example/a.jpg"))
        assertNull(GbImages.allowed("https://example.com/a.jpg"))
        assertNull(GbImages.allowed("not a url"))
        assertNull(GbImages.allowed(null))
    }
}
