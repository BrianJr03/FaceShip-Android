package jr.brian.faceship.home

import androidx.compose.runtime.Immutable

@Immutable
data class ModsUiState(
    /** True until the first load finishes. */
    val loading: Boolean = true,
    /** What the setup checklist shows; Play needs its game files. */
    val setup: GameSetup = GameSetup(),
    /** The mods that are on, in load order, then the ones that are off, by name. */
    val mods: List<ModItem> = emptyList(),
    val importing: Boolean = false,
    val message: HomeMessage? = null,
    /**
     * The mod the showcase shows: the filmstrip tile last focused or the deck row last tapped. Null
     * until either happens; [showcased] then falls back to the first mod.
     */
    val selectedMod: String? = null,
    /** The mod picked up with Y to reorder; left and right move it until A or Y drops it. */
    val carrying: String? = null,
    /** Counts Plays that asked for setup instead, so the checklist takes focus each time. */
    val setupAsked: Int = 0,
) {
    val gameFilesPresent: Boolean get() = setup.gameFiles.present

    val canPlay: Boolean get() = !loading && setup.complete

    /** Loaded and something Play needs is missing: Play reads Set up the game and opens the checklist. */
    val setupNeeded: Boolean get() = !loading && !setup.complete

    /** How many mods the next Play loads. */
    val enabledCount: Int get() = mods.count { it.enabled }

    /** [selectedMod] if it is still in the list. */
    val selectedItem: ModItem? get() = selectedMod?.let { name -> mods.firstOrNull { it.name == name } }

    /** What both screens highlight: [selectedItem], else the first mod. */
    val showcased: ModItem? get() = selectedItem ?: mods.firstOrNull()
}

@Immutable
data class ModItem(
    /** The mod's folder name, also its key. */
    val name: String,
    val enabled: Boolean,
    /** 1-based place in the load order; null while off. */
    val position: Int? = null,
    val canMoveUp: Boolean = false,
    val canMoveDown: Boolean = false,
    /** The XML files in its `riivolution` folder. */
    val xmls: List<String> = emptyList(),
    /** Who made it, when known (mods installed from GameBanana, later). */
    val author: String? = null,
    /** Its size on disk, when known. */
    val sizeBytes: Long? = null,
    /** Its cover from GameBanana (a `file://` URL), when known; a gradient tile otherwise. */
    val thumbnailUrl: String? = null,
)

/** This list with the item at [from] taken out and put back at [to]. */
fun <T> List<T>.moved(from: Int, to: Int): List<T> = toMutableList().apply { add(to, removeAt(from)) }

/** One message at a time, shown under Play until acted on or dismissed. */
sealed interface HomeMessage {
    /** An archive was installed as [mods] (folder names), all turned off. */
    data class Installed(val mods: List<String>) : HomeMessage

    /** [reason] is the Rust side's English text. */
    data class ImportFailed(val reason: String?) : HomeMessage

    data object ImportEmpty : HomeMessage

    data class SaveFailed(val reason: String?) : HomeMessage

    data class LoadFailed(val reason: String?) : HomeMessage

    /** A loadout was switched to without [mods] (folder names), which are no longer installed. */
    data class LoadoutMissing(val mods: List<String>) : HomeMessage

    /** A game bundle was imported: [files] files, [bytes] in all, with the HD pack if [hdPack]. */
    data class GameImported(val files: Int, val bytes: Long, val hdPack: Boolean) : HomeMessage
}

sealed interface ModsIntent {
    data object Refresh : ModsIntent

    /** The home screen came back to the front: checks the Galaxy theme's art against the game files. */
    data object Resumed : ModsIntent

    /** The home screen started ([on]) or stopped; while on and the game files are missing, they are watched for. */
    data class WatchGameFiles(val on: Boolean) : ModsIntent

    data class Toggle(val name: String) : ModsIntent

    /** Turns [name] off if it is on (safe mode's last mod after a crash). */
    data class TurnOff(val name: String) : ModsIntent

    data class MoveUp(val name: String) : ModsIntent

    data class MoveDown(val name: String) : ModsIntent

    /** [uri] is the content URI the system file picker returned. */
    data class Import(val uri: String) : ModsIntent

    /** Turns on the mods of the [HomeMessage.Installed] message. */
    data object TurnOnInstalled : ModsIntent

    /**
     * Turns on [mods] (folders just installed from GameBanana, not listed yet) at the end of the
     * load order, then starts the game with [play].
     */
    data class TurnOnNew(val mods: List<String>, val play: Boolean) : ModsIntent

    /** Starts the game, or opens the setup checklist while [ModsUiState.setupNeeded]. */
    data object Play : ModsIntent

    /** Shows the setup checklist (the Loadout tab) with focus on it. */
    data object OpenSetup : ModsIntent

    data object DismissMessage : ModsIntent

    /** A game bundle landed: says so under Play. */
    data class GameImported(val files: Int, val bytes: Long, val hdPack: Boolean) : ModsIntent

    /** A filmstrip tile gained focus or a deck row was tapped: both screens show [name]. */
    data class SelectMod(val name: String) : ModsIntent

    /** Drag on the deck: puts [name] (on) at [index] of the load order. */
    data class MoveTo(val name: String, val index: Int) : ModsIntent

    /** Y: picks up [name] (on) to reorder it with the gamepad. */
    data class PickUp(val name: String) : ModsIntent

    /** Left or right while carrying: moves the carried mod [by] places, unsaved until [Drop]. */
    data class MoveCarried(val by: Int) : ModsIntent

    /** A or Y while carrying: saves the new order. */
    data object Drop : ModsIntent

    /** B while carrying (or leaving the Loadout): puts the carried mod back where it was. */
    data object CancelCarry : ModsIntent

    /** A saved loadout: turns on [mods] in this order (the installed ones) and the rest off. */
    data class ApplyLoadout(val mods: List<String>) : ModsIntent

    /** Import from the bottom screen: opens the same file picker as the top screen's Import. */
    data object PickArchive : ModsIntent
}

sealed interface ModsEffect {
    /** Every save asked for before Play is on disk, so the game reads the list as shown. */
    data object StartGame : ModsEffect

    data object PickArchive : ModsEffect

    /** The deck goes to Loadout and the gamepad to the showcase, where the setup checklist is. */
    data object OpenSetup : ModsEffect

    /** An import made mods: the deck goes to Loadout, where they and the Installed message show. */
    data object Imported : ModsEffect
}
