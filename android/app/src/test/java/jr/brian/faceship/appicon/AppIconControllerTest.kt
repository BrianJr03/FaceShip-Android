package jr.brian.faceship.appicon

import jr.brian.faceship.settings.FakeGameDataRepository
import jr.brian.faceship.settings.GameDataStatus
import jr.brian.faceship.settings.GameFolder
import jr.brian.faceship.themeart.FakeThemeArtRepository
import jr.brian.faceship.themeart.ThemeArt
import jr.brian.faceship.themeart.ThemeArtState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class AppIconControllerTest {

    private val shortcut = FakeStarshipShortcut()
    private val themeArt = FakeThemeArtRepository(ThemeArtState.Ready(ThemeArt(ship = SHIP), partial = false))
    private var files: GameDataStatus? = FakeGameDataRepository.status()
    private var picks = 0

    private fun TestScope.controller(scope: CoroutineScope = backgroundScope) =
        AppIconController(scope, shortcut, themeArt, { files }, { picks++ })

    @Test
    fun `pinned comes from the system, read again on each check`() = runTest(UnconfinedTestDispatcher()) {
        val icon = controller()
        icon.check(resumed = false)
        assertFalse(icon.status.value.pinned)

        shortcut.pinned = true
        icon.check(resumed = false)
        assertTrue(icon.status.value.pinned)
        // No request was waiting, so it isn't announced as just added.
        assertNull(icon.status.value.notice)

        shortcut.pinned = false
        icon.check(resumed = true)
        assertFalse(icon.status.value.pinned)
    }

    @Test
    fun `a press asks the launcher, and coming back pinned says it was added`() = runTest(UnconfinedTestDispatcher()) {
        val icon = controller()
        icon.pressStarship(onBottomScreen = true)
        assertEquals(listOf(SHIP), shortcut.requested)
        assertEquals(PinConfirm.TopScreen, icon.status.value.confirming)

        shortcut.pinned = true
        icon.setVisible(true)
        assertNull(icon.status.value.confirming)
        assertTrue(icon.status.value.pinned)
        assertEquals(AppIconNotice.Added, icon.status.value.notice)
        assertEquals(1, icon.status.value.refocus)
    }

    @Test
    fun `the launcher's callback also confirms the pin`() = runTest(UnconfinedTestDispatcher()) {
        val icon = controller()
        icon.pressStarship(onBottomScreen = false)
        assertEquals(PinConfirm.Here, icon.status.value.confirming)

        shortcut.pinned = true
        shortcut.events.emit(Unit)
        assertEquals(AppIconNotice.Added, icon.status.value.notice)
        assertNull(icon.status.value.confirming)

        // The app comes back after the callback: focus still returns to the Starship, once.
        icon.setVisible(true)
        assertEquals(1, icon.status.value.refocus)
        icon.setVisible(false)
        icon.setVisible(true)
        assertEquals(1, icon.status.value.refocus)
    }

    @Test
    fun `declining shows nothing and puts focus back`() = runTest(UnconfinedTestDispatcher()) {
        val icon = controller()
        icon.pressStarship(onBottomScreen = false)
        icon.setVisible(true)
        assertNull(icon.status.value.confirming)
        assertNull(icon.status.value.notice)
        assertFalse(icon.status.value.pinned)
        assertEquals(1, icon.status.value.refocus)
    }

    @Test
    fun `a refused request says so`() = runTest(UnconfinedTestDispatcher()) {
        shortcut.refuse = true
        val icon = controller()
        icon.pressStarship(onBottomScreen = false)
        assertEquals(AppIconNotice.PinFailed, icon.status.value.notice)
        assertNull(icon.status.value.confirming)
    }

    @Test
    fun `pressing a pinned Starship redraws it without asking again`() = runTest(UnconfinedTestDispatcher()) {
        shortcut.pinned = true
        val icon = controller()
        icon.check(resumed = false)
        icon.pressStarship(onBottomScreen = false)
        assertEquals(emptyList<String>(), shortcut.requested)
        assertEquals(listOf(SHIP), shortcut.updated)
        assertEquals(AppIconNotice.Updated, icon.status.value.notice)
    }

    @Test
    fun `the Planet shows the removal help only while the Starship is pinned`() = runTest(UnconfinedTestDispatcher()) {
        val icon = controller()
        icon.check(resumed = false)
        icon.pressPlanet()
        assertNull(icon.status.value.notice)

        shortcut.pinned = true
        icon.check(resumed = false)
        icon.pressPlanet()
        assertEquals(AppIconNotice.PlanetHelp, icon.status.value.notice)

        shortcut.pinned = false
        icon.check(resumed = true)
        assertNull(icon.status.value.notice)
    }

    @Test
    fun `with no art yet a press gets it, then pins while Settings is showing`() = runTest(UnconfinedTestDispatcher()) {
        themeArt.state.value = ThemeArtState.None
        val icon = controller()
        icon.setVisible(true)
        icon.pressStarship(onBottomScreen = false)
        assertEquals(1, themeArt.builds)
        assertTrue(icon.status.value.pinAfterArt)

        themeArt.state.value = ThemeArtState.Ready(ThemeArt(ship = SHIP), partial = false)
        assertFalse(icon.status.value.pinAfterArt)
        assertEquals(listOf(SHIP), shortcut.requested)
    }

    @Test
    fun `art that arrives after Settings closed waits for the next press`() = runTest(UnconfinedTestDispatcher()) {
        themeArt.state.value = ThemeArtState.None
        val icon = controller()
        icon.pressStarship(onBottomScreen = false)
        icon.setVisible(false)

        themeArt.state.value = ThemeArtState.Ready(ThemeArt(ship = SHIP), partial = false)
        assertFalse(icon.status.value.pinAfterArt)
        assertEquals(emptyList<String>(), shortcut.requested)
    }

    @Test
    fun `new art redraws a pinned Starship quietly`() = runTest(UnconfinedTestDispatcher()) {
        shortcut.pinned = true
        val icon = controller()
        icon.check(resumed = false)

        themeArt.state.value = ThemeArtState.Ready(ThemeArt(ship = NEW_SHIP), partial = false)
        assertEquals(listOf(NEW_SHIP), shortcut.updated)
        assertNull(icon.status.value.notice)
    }

    @Test
    fun `missing game files send the press to setup`() = runTest(UnconfinedTestDispatcher()) {
        files = files?.copy(gameFiles = GameFolder(present = false, path = "extracted"))
        val icon = controller()
        icon.pressStarship(onBottomScreen = false)
        assertEquals(emptyList<String>(), shortcut.requested)
        assertEquals(0, themeArt.builds)
    }

    @Test
    fun `a launcher that can't pin gets the picture saved where the player picks`() = runTest(UnconfinedTestDispatcher()) {
        shortcut.supported = false
        val icon = controller()
        icon.check(resumed = false)
        icon.pressStarship(onBottomScreen = false)
        assertEquals(1, picks)

        icon.writePicture(null)
        assertNull(icon.status.value.notice)
        icon.writePicture(TARGET)
        assertEquals(listOf(TARGET), shortcut.saved)
        assertEquals(AppIconNotice.Saved, icon.status.value.notice)

        shortcut.refuse = true
        icon.writePicture(TARGET)
        assertEquals(AppIconNotice.SaveFailed, icon.status.value.notice)
    }

    private class FakeStarshipShortcut : StarshipShortcut {
        val events = MutableSharedFlow<Unit>()
        override val pinnedEvents = events
        var supported = true
        var pinned = false
        var refuse = false
        val requested = mutableListOf<String>()
        val updated = mutableListOf<String>()
        val saved = mutableListOf<String>()

        override suspend fun supported(): Boolean = supported

        override suspend fun pinned(): Boolean = pinned

        override suspend fun request(shipPath: String): Result<Unit> = result { requested += shipPath }

        override suspend fun update(shipPath: String): Result<Unit> = result { updated += shipPath }

        override suspend fun savePicture(shipPath: String, uri: String): Result<Unit> = result { saved += uri }

        private fun result(work: () -> Unit): Result<Unit> =
            if (refuse) Result.failure(IllegalStateException("refused")) else Result.success(work())
    }

    private companion object {
        const val SHIP = "/data/theme-art/v1/build-1/ship.png"
        const val NEW_SHIP = "/data/theme-art/v1/build-2/ship.png"
        const val TARGET = "content://documents/faceship-starship.png"
    }
}
