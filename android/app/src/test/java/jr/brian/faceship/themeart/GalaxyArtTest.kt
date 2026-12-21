package jr.brian.faceship.themeart

import jr.brian.faceship.settings.AppSettings
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.ui.components.starBits
import jr.brian.faceship.ui.theme.fsSkyFor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GalaxyArtTest {

    private val full = ThemeArt(
        logo = "/art/logo.png",
        backdrop = "/art/backdrop.png",
        starPointer = "/art/star_pointer.png",
        starIcon = "/art/star_icon.png",
        ship = "/art/ship.png",
    )
    private val ready = ThemeArtState.Ready(full, partial = false)

    @Test
    fun `only Galaxy with the switch on and built art gets the art`() {
        assertEquals(full, themeArtFor(ThemeChoice.Galaxy, useGameArt = true, state = ready))
        assertNull(themeArtFor(ThemeChoice.Galaxy, useGameArt = false, state = ready))
        ThemeChoice.entries.filter { it != ThemeChoice.Galaxy }.forEach {
            assertNull(it.key, themeArtFor(it, useGameArt = true, state = ready))
        }
        listOf(
            ThemeArtState.None,
            ThemeArtState.Building(0.5f),
            ThemeArtState.Failed(ThemeArtFailure.NOTHING_FOUND),
        ).forEach { assertNull(it.toString(), themeArtFor(ThemeChoice.Galaxy, useGameArt = true, state = it)) }
    }

    @Test
    fun `the game art switch is on until the setting exists`() {
        assertTrue(useGameArt(AppSettings()))
    }

    @Test
    fun `the header shows the logo, else the app name, only in a theme with a header`() {
        assertEquals(ShowcaseHeader.None, showcaseHeader(themeHasHeader = false, art = full))
        assertEquals(ShowcaseHeader.Logo("/art/logo.png"), showcaseHeader(themeHasHeader = true, art = full))
        assertEquals(ShowcaseHeader.AppName, showcaseHeader(themeHasHeader = true, art = full.copy(logo = null)))
        assertEquals(ShowcaseHeader.AppName, showcaseHeader(themeHasHeader = true, art = null))
    }

    @Test
    fun `only Galaxy has the header and the Star Bit burst`() = ThemeChoice.entries.forEach {
        val galaxy = it == ThemeChoice.Galaxy
        assertEquals(it.key, galaxy, fsSkyFor(it).showcaseHeader)
        assertEquals(it.key, galaxy, fsSkyFor(it).starBitBurst)
    }

    @Test
    fun `only the showcase draws the skybox`() {
        assertEquals("/art/backdrop.png", backdropFor(ArtGround.Showcase, full))
        assertNull(backdropFor(ArtGround.Deck, full))
        assertNull(backdropFor(ArtGround.Showcase, full.copy(backdrop = null)))
        assertNull(backdropFor(ArtGround.Showcase, null))
    }

    @Test
    fun `the hero mark is the Starship, else the planet`() {
        assertEquals(HeroMarkArt.Ship("/art/ship.png"), heroMarkArt(full))
        assertEquals(HeroMarkArt.Planet, heroMarkArt(full.copy(ship = null)))
        assertEquals(HeroMarkArt.Planet, heroMarkArt(null))
    }

    @Test
    fun `a missing or broken picture falls back, a decoding one waits`() {
        assertEquals(ArtLoad.Fallback, ArtLoad.of(path = null, loaded = false, failed = false))
        assertEquals(ArtLoad.Fallback, ArtLoad.of(path = "/art/ship.png", loaded = false, failed = true))
        assertEquals(ArtLoad.Waiting, ArtLoad.of(path = "/art/ship.png", loaded = false, failed = false))
        assertEquals(ArtLoad.Shown, ArtLoad.of(path = "/art/ship.png", loaded = true, failed = false))
    }

    @Test
    fun `success bursts, fades under reduced motion, and is quiet without a burst`() {
        assertEquals(SuccessFlourish.Burst, successFlourish(themeHasBurst = true, reducedMotion = false))
        assertEquals(SuccessFlourish.Fade, successFlourish(themeHasBurst = true, reducedMotion = true))
        assertEquals(SuccessFlourish.None, successFlourish(themeHasBurst = false, reducedMotion = false))
        assertEquals(SuccessFlourish.None, successFlourish(themeHasBurst = false, reducedMotion = true))
    }

    @Test
    fun `the Star Bits are the same every time and fly within their reach`() {
        val bits = starBits(14)
        assertEquals(bits, starBits(14))
        assertEquals(14, bits.size)
        assertTrue(bits.all { it.reach in 0f..1f })
    }
}
