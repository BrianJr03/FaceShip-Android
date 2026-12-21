package jr.brian.faceship.appicon

import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import jr.brian.faceship.R
import jr.brian.faceship.settings.GameDataStatus
import jr.brian.faceship.themeart.ThemeArtFailure
import jr.brian.faceship.themeart.ThemeArtState

/** Where the Starship's picture stands: the game files and the theme art's ship. */
@Immutable
sealed interface StarshipArt {
    /** The game files weren't looked at yet. */
    data object Checking : StarshipArt

    data object NeedsGameFiles : StarshipArt

    /** Game files, but no art taken from them yet. */
    data object NotBuilt : StarshipArt

    data class Building(val progress: Float) : StarshipArt

    data class Failed(val reason: ThemeArtFailure) : StarshipArt

    /** The game files have no picture of the ship. */
    data object NoShip : StarshipArt

    /** The ship's PNG in the theme art cache. */
    data class Ready(val path: String) : StarshipArt
}

fun starshipArt(files: GameDataStatus?, art: ThemeArtState): StarshipArt {
    val present = files?.gameFiles?.present
    return when {
        art is ThemeArtState.Building -> StarshipArt.Building(art.progress)
        present == null -> StarshipArt.Checking
        !present -> StarshipArt.NeedsGameFiles
        art is ThemeArtState.Ready -> art.art.ship?.let(StarshipArt::Ready) ?: StarshipArt.NoShip
        art is ThemeArtState.Failed ->
            if (art.reason == ThemeArtFailure.NOTHING_FOUND) StarshipArt.NoShip else StarshipArt.Failed(art.reason)
        else -> StarshipArt.NotBuilt
    }
}

/** Where the launcher's confirmation for the Starship shortcut is waiting. */
enum class PinConfirm {
    /** Over the screen the press came from. */
    Here,

    /** On the top screen, while the press came from the bottom one. */
    TopScreen,
}

/** A line under the app icon choices after something happened. */
enum class AppIconNotice(@param:StringRes val messageRes: Int, val error: Boolean = false) {
    Added(R.string.settings_app_icon_added),
    Updated(R.string.settings_app_icon_updated),
    PinFailed(R.string.settings_app_icon_pin_failed, error = true),
    PlanetHelp(R.string.settings_app_icon_planet_help),
    Saved(R.string.settings_app_icon_saved),
    SaveFailed(R.string.settings_app_icon_save_failed, error = true),
}

/**
 * The home screen's side of the app icon. The system is the source of truth: [pinned] is whether
 * the Starship shortcut is pinned now, so nothing is saved (or backed up) for it.
 */
@Immutable
data class AppIconStatus(
    /** The current home screen app takes pinned shortcuts. */
    val supported: Boolean = true,
    val pinned: Boolean = false,
    /** A pin request is waiting on the launcher's confirmation. */
    val confirming: PinConfirm? = null,
    val notice: AppIconNotice? = null,
    /** Starship was pressed with no art yet: once the art is ready, pin (or redraw) it. */
    val pinAfterArt: Boolean = false,
    /** Goes up when the launcher's confirmation closes, so gamepad focus goes back to the Starship. */
    val refocus: Int = 0,
)

/** What pressing the Starship does now. */
enum class StarshipPress { Nothing, GoToGameFiles, GetArt, Pin, Update, SavePicture }

fun starshipPress(art: StarshipArt, status: AppIconStatus): StarshipPress = when (art) {
    StarshipArt.Checking, is StarshipArt.Building, StarshipArt.NoShip -> StarshipPress.Nothing
    StarshipArt.NeedsGameFiles -> StarshipPress.GoToGameFiles
    StarshipArt.NotBuilt, is StarshipArt.Failed -> StarshipPress.GetArt
    is StarshipArt.Ready -> when {
        status.pinned -> StarshipPress.Update
        !status.supported -> StarshipPress.SavePicture
        else -> StarshipPress.Pin
    }
}

/** Pressing the Planet: it is already the icon unless the Starship is pinned, which only the player can remove. */
fun planetNotice(status: AppIconStatus): AppIconNotice? = if (status.pinned) AppIconNotice.PlanetHelp else null
