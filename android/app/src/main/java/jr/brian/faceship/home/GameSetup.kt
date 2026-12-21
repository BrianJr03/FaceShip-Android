package jr.brian.faceship.home

import androidx.compose.runtime.Immutable
import jr.brian.faceship.settings.DriverPackageStatus
import jr.brian.faceship.settings.GameDataStatus
import jr.brian.faceship.settings.GameFilesSnapshot
import jr.brian.faceship.settings.GameFolder

/** The first-launch checklist: the game files Play needs, then the optional HD pack and driver package. */
@Immutable
data class GameSetup(
    val gameFiles: GameFolder = GameFolder(present = true, path = ""),
    val hdPack: GameFolder = GameFolder(present = false, path = ""),
    val driver: DriverPackageStatus = DriverPackageStatus.None,
    val driverPath: String = "",
)

/**
 * The checklist from the game folder's [status]. [fakeMissing] (an adb dev extra) hides the game
 * files; [scratch] (another dev extra) takes the game files from a scratch folder instead. A
 * folder that can't be read counts as missing and keeps the [previous] paths.
 */
internal fun gameSetup(
    status: Result<GameDataStatus>,
    fakeMissing: Boolean,
    previous: GameSetup,
    scratch: Result<GameFilesSnapshot>? = null,
): GameSetup {
    val missing = previous.gameFiles.copy(present = false)
    val read = status.getOrNull() ?: return previous.copy(gameFiles = missing)
    val gameFiles = if (scratch == null) read.gameFiles else scratch.getOrNull()?.folder ?: missing
    return GameSetup(
        gameFiles = gameFiles.copy(present = gameFiles.present && !fakeMissing),
        hdPack = GameFolder(present = read.hdPack.present, path = read.hdPack.path),
        driver = read.driver,
        driverPath = read.driverPath,
    )
}
