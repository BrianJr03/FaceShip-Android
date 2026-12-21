package jr.brian.faceship.home

import jr.brian.faceship.settings.DriverPackageStatus
import jr.brian.faceship.settings.FakeGameDataRepository
import jr.brian.faceship.settings.GameFilesSnapshot
import jr.brian.faceship.settings.GameFolder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GameSetupTest {

    private val read = FakeGameDataRepository.status().copy(
        driver = DriverPackageStatus.Installed(name = "Turnip", driverVersion = null, packageVersion = null),
    )

    @Test
    fun `takes each item's status and path from the game folder`() {
        val setup = gameSetup(Result.success(read), fakeMissing = false, previous = GameSetup())

        assertEquals(read.gameFiles, setup.gameFiles)
        assertEquals(GameFolder(present = false, path = read.hdPack.path), setup.hdPack)
        assertEquals(read.driver, setup.driver)
        assertEquals(read.driverPath, setup.driverPath)
    }

    @Test
    fun `the dev extra hides only the game files`() {
        val setup = gameSetup(Result.success(read), fakeMissing = true, previous = GameSetup())

        assertFalse(setup.gameFiles.present)
        assertEquals(read.gameFiles.path, setup.gameFiles.path)
        assertEquals(read.driver, setup.driver)
    }

    @Test
    fun `a failed read counts as missing and keeps the last paths`() {
        val previous = gameSetup(Result.success(read), fakeMissing = false, previous = GameSetup())
        assertTrue(previous.gameFiles.present)

        val setup = gameSetup(Result.failure(IllegalStateException("unreadable")), fakeMissing = false, previous = previous)

        assertEquals(previous.copy(gameFiles = previous.gameFiles.copy(present = false)), setup)
    }

    @Test
    fun `a scratch folder replaces the game files, and the fake still hides them`() {
        val scratch = Result.success(GameFilesSnapshot(GameFolder(present = true, path = "scratch")))

        assertEquals(GameFolder(true, "scratch"), gameSetup(Result.success(read), false, GameSetup(), scratch).gameFiles)
        assertFalse(gameSetup(Result.success(read), true, GameSetup(), scratch).gameFiles.present)

        val previous = gameSetup(Result.success(read), false, GameSetup())
        val failed = gameSetup(Result.success(read), false, previous, Result.failure(IllegalStateException("gone")))
        assertEquals(previous.gameFiles.copy(present = false), failed.gameFiles)
    }
}
