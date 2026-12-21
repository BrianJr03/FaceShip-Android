package jr.brian.faceship.appicon

import jr.brian.faceship.settings.FakeGameDataRepository
import jr.brian.faceship.settings.GameFolder
import jr.brian.faceship.themeart.ThemeArt
import jr.brian.faceship.themeart.ThemeArtFailure
import jr.brian.faceship.themeart.ThemeArtState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AppIconTest {

    private val present = FakeGameDataRepository.status()
    private val missing = present.copy(gameFiles = GameFolder(present = false, path = "extracted"))
    private val withShip = ThemeArtState.Ready(ThemeArt(ship = SHIP), partial = false)

    @Test
    fun `the Starship is available only with game files and a ship picture`() {
        assertEquals(StarshipArt.Checking, starshipArt(null, ThemeArtState.None))
        assertEquals(StarshipArt.NeedsGameFiles, starshipArt(missing, withShip))
        assertEquals(StarshipArt.NotBuilt, starshipArt(present, ThemeArtState.None))
        assertEquals(StarshipArt.Building(0.4f), starshipArt(missing, ThemeArtState.Building(0.4f)))
        assertEquals(StarshipArt.Ready(SHIP), starshipArt(present, withShip))
        assertEquals(StarshipArt.NoShip, starshipArt(present, ThemeArtState.Ready(ThemeArt(logo = "logo.png"), partial = true)))
        assertEquals(StarshipArt.NoShip, starshipArt(present, ThemeArtState.Failed(ThemeArtFailure.NOTHING_FOUND)))
        assertEquals(
            StarshipArt.Failed(ThemeArtFailure.NOT_SAVED),
            starshipArt(present, ThemeArtState.Failed(ThemeArtFailure.NOT_SAVED)),
        )
    }

    @Test
    fun `pressing the Starship does what its state allows`() {
        val idle = AppIconStatus()
        assertEquals(StarshipPress.Nothing, starshipPress(StarshipArt.Checking, idle))
        assertEquals(StarshipPress.Nothing, starshipPress(StarshipArt.Building(0f), idle))
        assertEquals(StarshipPress.Nothing, starshipPress(StarshipArt.NoShip, idle))
        assertEquals(StarshipPress.GoToGameFiles, starshipPress(StarshipArt.NeedsGameFiles, idle))
        assertEquals(StarshipPress.GoToGameFiles, starshipPress(StarshipArt.NeedsGameFiles, idle.copy(pinned = true)))
        assertEquals(StarshipPress.GetArt, starshipPress(StarshipArt.NotBuilt, idle))
        assertEquals(StarshipPress.GetArt, starshipPress(StarshipArt.Failed(ThemeArtFailure.NOT_SAVED), idle))
        assertEquals(StarshipPress.Pin, starshipPress(StarshipArt.Ready(SHIP), idle))
        assertEquals(StarshipPress.Update, starshipPress(StarshipArt.Ready(SHIP), idle.copy(pinned = true)))
        assertEquals(StarshipPress.SavePicture, starshipPress(StarshipArt.Ready(SHIP), idle.copy(supported = false)))
    }

    @Test
    fun `the Planet explains how to remove a pinned Starship`() {
        assertNull(planetNotice(AppIconStatus()))
        assertEquals(AppIconNotice.PlanetHelp, planetNotice(AppIconStatus(pinned = true)))
    }

    private companion object {
        const val SHIP = "/data/theme-art/v1/build-1/ship.png"
    }
}
