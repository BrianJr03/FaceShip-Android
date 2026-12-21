package jr.brian.faceship.mods

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class GameBananaJsonTest {

    @Test
    fun aPageIsRead() {
        val page = GameBananaJson.page(PAGE)
        assertEquals(2, page.mods.size)
        assertEquals(34L, page.total)
        assertFalse(page.complete)
        val first = page.mods[0]
        assertEquals(1L, first.id)
        assertEquals("Luigi", first.name)
        assertEquals("someone", first.author)
        assertEquals("https://images.gamebanana.com/img/ss/mods/530-90_a.jpg", first.thumbnailUrl)
        assertEquals(5L, first.likes)
        assertEquals(200L, first.updatedEpochSeconds)
        assertNull(page.mods[1].thumbnailUrl)
    }

    @Test
    fun detailsAreRead() {
        val details = GameBananaJson.details(DETAILS)
        assertEquals("Starshine", details.name)
        assertEquals("", details.summary)
        assertEquals("Hello\nthere", details.description)
        assertEquals(30L, details.downloads)
        assertEquals("https://images.gamebanana.com/img/ss/mods/800-90_x.jpg", details.screenshots[0].largeUrl)
        assertEquals(listOf("mediafire.com"), details.elsewhere)
        val (zip, rar) = details.files
        assertTrue(zip.installable)
        assertNull(zip.blocker)
        assertEquals(GbArchiveFormat.ZIP, zip.format)
        assertEquals(100L, zip.sizeBytes)
        assertFalse(rar.installable)
        // An old blocker key the app no longer knows reads as no reason, still not installable.
        assertNull(rar.blocker)
        assertEquals(GbArchiveFormat.RAR, rar.format)
    }

    @Test
    fun errorsBecomeExceptions() {
        val error = assertThrows(ModBridgeException::class.java) {
            GameBananaJson.page("""{"error": "GameBanana: timed out"}""")
        }
        assertEquals("GameBanana: timed out", error.message)
        assertThrows(ModBridgeException::class.java) { GameBananaJson.details(null) }
        assertThrows(ModBridgeException::class.java) { GameBananaJson.details("not json") }
    }

    @Test
    fun progressAndPathAreRead() {
        assertEquals(10L to 100L, GameBananaJson.progress("""{"done": 10, "total": 100}"""))
        assertEquals("/cache/gamebanana/a.zip", GameBananaJson.downloadedPath("""{"path": "/cache/gamebanana/a.zip"}"""))
    }

    companion object {
        const val PAGE = """{"mods": [
            {"id": 1, "name": "Luigi", "author": "someone", "category": "Skins", "version": "1.1a",
             "thumbnail": "https://images.gamebanana.com/img/ss/mods/530-90_a.jpg", "likes": 5, "views": 900, "updated": 200},
            {"id": 4, "name": "Old", "author": "", "category": "", "version": "", "thumbnail": null, "likes": 0, "views": 0, "updated": 50}
            ], "total": 34, "complete": false}"""

        const val DETAILS = """{"id": 9, "name": "Starshine", "author": "SPG64", "category": "Maps", "version": "",
            "summary": "", "description": "Hello\nthere", "downloads": 30, "likes": 0, "views": 0, "updated": 5,
            "screenshots": [{"small": "https://images.gamebanana.com/img/ss/mods/220-90_x.jpg",
                             "large": "https://images.gamebanana.com/img/ss/mods/800-90_x.jpg", "caption": ""}],
            "files": [
              {"id": 7, "name": "s.zip", "size": 100, "md5": "abc", "format": "zip", "description": "", "downloads": 0,
               "added": 0, "installable": true, "blocker": null},
              {"id": 8, "name": "s.rar", "size": 90, "md5": "d", "format": "rar", "description": "", "downloads": 0,
               "added": 0, "installable": false, "blocker": "rar"}],
            "elsewhere": ["mediafire.com"], "pageUrl": "https://gamebanana.com/mods/9"}"""
    }
}
