package jr.brian.faceship.settings

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PrefsSettingsRepositoryTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()

    private fun repository() = PrefsSettingsRepository(lazyOf(prefs), dispatcher)

    @Test
    fun `stars animate by default`() = runTest(dispatcher) {
        assertEquals(AppSettings(animateStars = true), repository().settings.first())
    }

    @Test
    fun `a saved choice survives a new repository`() = runTest(dispatcher) {
        assertTrue(repository().setAnimateStars(false).isSuccess)

        assertEquals(AppSettings(animateStars = false), repository().settings.first())
    }

    @Test
    fun `collectors hear a change at once`() = runTest(dispatcher) {
        val repository = repository()
        val seen = mutableListOf<AppSettings>()
        val collecting = launch { repository.settings.toList(seen) }

        repository.setAnimateStars(false)
        repository.setAnimateStars(true)
        collecting.cancel()

        assertEquals(listOf(true, false, true), seen.map { it.animateStars })
    }

    @Test
    fun `a failed save is a failure and keeps the old value`() = runTest(dispatcher) {
        prefs.failCommits = true
        val repository = repository()

        assertTrue(repository.setAnimateStars(false).isFailure)
        assertEquals(AppSettings(animateStars = true), repository.settings.first())
    }

    @Test
    fun `the ship starts in its corner`() = runTest(dispatcher) {
        assertNull(repository().settings.first().shipPosition)
    }

    @Test
    fun `a saved ship position survives a new repository`() = runTest(dispatcher) {
        assertTrue(repository().setShipPosition(ShipPosition(0.25f, 0.75f)).isSuccess)

        assertEquals(ShipPosition(0.25f, 0.75f), repository().settings.first().shipPosition)
    }

    @Test
    fun `a ship position off the screen is clamped`() = runTest(dispatcher) {
        repository().setShipPosition(ShipPosition(-0.5f, 3f))

        assertEquals(ShipPosition(0f, 1f), repository().settings.first().shipPosition)
    }

    @Test
    fun `a ship position that is not a number is refused`() = runTest(dispatcher) {
        val repository = repository()
        repository.setShipPosition(ShipPosition(0.5f, 0.5f))

        assertTrue(repository.setShipPosition(ShipPosition(Float.NaN, 0.5f)).isFailure)
        assertEquals(ShipPosition(0.5f, 0.5f), repository.settings.first().shipPosition)
    }

    @Test
    fun `resetting the ship forgets its position`() = runTest(dispatcher) {
        val repository = repository()
        repository.setShipPosition(ShipPosition(0.1f, 0.2f))

        assertTrue(repository.setShipPosition(null).isSuccess)
        assertNull(repository().settings.first().shipPosition)
        assertTrue(repository().settings.first().animateStars)
    }

    @Test
    fun `a stored ship position out of range reads clamped`() = runTest(dispatcher) {
        prefs.edit().putFloat("ship_x", 2f).putFloat("ship_y", -1f).commit()

        assertEquals(ShipPosition(1f, 0f), repository().settings.first().shipPosition)
    }

    @Test
    fun `the ship is Large until another size is chosen`() = runTest(dispatcher) {
        assertEquals(ShipSize.Large, repository().settings.first().shipSize)

        assertTrue(repository().setShipSize(ShipSize.Small).isSuccess)
        assertEquals(ShipSize.Small, repository().settings.first().shipSize)
        assertEquals("small", prefs.getString(PrefsSettingsRepository.KEY_SHIP_SIZE, null))
    }

    @Test
    fun `a ship size lives in the backed up settings file beside the ship position`() = runTest(dispatcher) {
        val repository = repository()
        repository.setShipPosition(ShipPosition(0.9f, 0.9f))
        repository.setShipSize(ShipSize.Medium)

        val read = repository().settings.first()
        assertEquals(ShipSize.Medium, read.shipSize)
        assertEquals(ShipPosition(0.9f, 0.9f), read.shipPosition)
        assertEquals("settings", PrefsSettingsRepository.PREFS)
    }

    @Test
    fun `an unknown stored ship size reads as Large`() = runTest(dispatcher) {
        prefs.edit().putString(PrefsSettingsRepository.KEY_SHIP_SIZE, "huge").commit()

        assertEquals(ShipSize.Large, repository().settings.first().shipSize)
    }

    @Test
    fun `a failed ship size save keeps the old size`() = runTest(dispatcher) {
        prefs.failCommits = true
        val repository = repository()

        assertTrue(repository.setShipSize(ShipSize.Small).isFailure)
        assertEquals(ShipSize.Large, repository.settings.first().shipSize)
    }

    @Test
    fun `no driver is chosen until one is saved`() = runTest(dispatcher) {
        assertEquals(DriverSetting(), repository().settings.first().driver)

        assertTrue(repository().setActiveDriver("mesa-turnip").isSuccess)
        assertEquals(DriverSetting(chosen = "mesa-turnip"), repository().settings.first().driver)
    }

    @Test
    fun `the choice from before the driver store is read beside the new one`() = runTest(dispatcher) {
        prefs.edit().putString("driver", "system").commit()

        assertEquals(DriverSetting(legacyChoice = "system"), repository().settings.first().driver)
    }

    @Test
    fun `the second screen is used until it is turned off`() = runTest(dispatcher) {
        assertTrue(repository().settings.first().useSecondScreen)

        assertTrue(repository().setUseSecondScreen(false).isSuccess)
        assertFalse(repository().settings.first().useSecondScreen)
        assertFalse(prefs.getBoolean(PrefsSettingsRepository.KEY_USE_SECOND_SCREEN, true))
    }

    @Test
    fun `a failed second screen save keeps it on`() = runTest(dispatcher) {
        prefs.failCommits = true
        val repository = repository()

        assertTrue(repository.setUseSecondScreen(false).isFailure)
        assertTrue(repository.settings.first().useSecondScreen)
    }

    @Test
    fun `Observatory is the theme until another is chosen`() = runTest(dispatcher) {
        assertEquals(ThemeChoice.Observatory, repository().settings.first().theme)
        assertTrue(repository().setTheme(ThemeChoice.Oled).isSuccess)

        assertEquals(ThemeChoice.Oled, repository().settings.first().theme)
    }

    @Test
    fun `an unknown stored theme reads as Observatory`() = runTest(dispatcher) {
        prefs.edit().putString(PrefsSettingsRepository.KEY_THEME, "retired").commit()

        assertEquals(ThemeChoice.Observatory, repository().settings.first().theme)
    }

    @Test
    fun `Riivolution only is off until turned on, and stays on`() = runTest(dispatcher) {
        assertFalse(repository().settings.first().discoverRiivolutionOnly)
        assertTrue(repository().setDiscoverRiivolutionOnly(true).isSuccess)

        assertTrue(repository().settings.first().discoverRiivolutionOnly)
        assertTrue(prefs.getBoolean(PrefsSettingsRepository.KEY_DISCOVER_RIIVOLUTION_ONLY, false))
    }
}
