package jr.brian.faceship.home

import androidx.compose.runtime.Immutable
import jr.brian.faceship.game.GameLibraryStatus
import jr.brian.faceship.game.UnusableReason
import jr.brian.faceship.settings.DriverPackageStatus
import jr.brian.faceship.settings.GameDataStatus
import jr.brian.faceship.settings.GameFilesSnapshot
import jr.brian.faceship.settings.GameFolder

/** The game library as the checklist shows it; only [Ready] lets Play start the game. */
@Immutable
sealed interface LibrarySetup {
    data class Ready(val bundled: Boolean) : LibrarySetup

    data object Missing : LibrarySetup

    data class Unusable(val reason: UnusableReason) : LibrarySetup
}

/** [status] for the checklist; [fakeMissing] (an adb dev extra) hides a library that is there. */
internal fun librarySetup(status: GameLibraryStatus, fakeMissing: Boolean): LibrarySetup = when {
    fakeMissing -> LibrarySetup.Missing
    status is GameLibraryStatus.Ready -> LibrarySetup.Ready(status.bundled)
    status is GameLibraryStatus.Unusable -> LibrarySetup.Unusable(status.reason)
    else -> LibrarySetup.Missing
}

/**
 * The first-launch checklist: the game files and game library Play needs, then the optional HD
 * pack and driver package.
 */
@Immutable
data class GameSetup(
    val gameFiles: GameFolder = GameFolder(present = true, path = ""),
    val library: LibrarySetup = LibrarySetup.Ready(bundled = false),
    val hdPack: GameFolder = GameFolder(present = false, path = ""),
    val driver: DriverPackageStatus = DriverPackageStatus.None,
    val driverPath: String = "",
) {
    val libraryReady: Boolean get() = library is LibrarySetup.Ready

    /** Everything Play needs is in place. */
    val complete: Boolean get() = gameFiles.present && libraryReady
}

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
    library: LibrarySetup = previous.library,
): GameSetup {
    val missing = previous.gameFiles.copy(present = false)
    val read = status.getOrNull() ?: return previous.copy(gameFiles = missing, library = library)
    val gameFiles = if (scratch == null) read.gameFiles else scratch.getOrNull()?.folder ?: missing
    return GameSetup(
        gameFiles = gameFiles.copy(present = gameFiles.present && !fakeMissing),
        library = library,
        hdPack = GameFolder(present = read.hdPack.present, path = read.hdPack.path),
        driver = read.driver,
        driverPath = read.driverPath,
    )
}
