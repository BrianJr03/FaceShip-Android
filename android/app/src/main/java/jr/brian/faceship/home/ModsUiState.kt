package jr.brian.faceship.home

import androidx.compose.runtime.Immutable

@Immutable
data class ModsUiState(
    /** True until the first load finishes. */
    val loading: Boolean = true,
    val gameFilesPresent: Boolean = true,
    /** The mods that are on, in load order, then the ones that are off, by name. */
    val mods: List<ModItem> = emptyList(),
    val importing: Boolean = false,
    val message: HomeMessage? = null,
    /** The mod whose row has gamepad focus; null while Play, Import or a banner has it. */
    val selectedMod: String? = null,
) {
    val canPlay: Boolean get() = !loading && gameFilesPresent

    /** How many mods the next Play loads. */
    val enabledCount: Int get() = mods.count { it.enabled }

    /** [selectedMod] if it is still in the list. */
    val selectedItem: ModItem? get() = selectedMod?.let { name -> mods.firstOrNull { it.name == name } }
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
)

/** One message at a time, shown under Play until acted on or dismissed. */
sealed interface HomeMessage {
    /** A zip was installed as [mods] (folder names), all turned off. */
    data class Installed(val mods: List<String>) : HomeMessage

    /** [reason] is the Rust side's English text. */
    data class ImportFailed(val reason: String) : HomeMessage

    data object ImportEmpty : HomeMessage

    data class SaveFailed(val reason: String) : HomeMessage

    data class LoadFailed(val reason: String) : HomeMessage
}

sealed interface ModsIntent {
    data object Refresh : ModsIntent

    data class Toggle(val name: String) : ModsIntent

    /** Turns [name] off if it is on (safe mode's last mod after a crash). */
    data class TurnOff(val name: String) : ModsIntent

    data class MoveUp(val name: String) : ModsIntent

    data class MoveDown(val name: String) : ModsIntent

    /** [uri] is the content URI the system file picker returned. */
    data class Import(val uri: String) : ModsIntent

    /** Turns on the mods of the [HomeMessage.Installed] message. */
    data object TurnOnInstalled : ModsIntent

    data object Play : ModsIntent

    data object DismissMessage : ModsIntent

    /** A row gained focus: [name] for a mod, null for Play, Import or a banner. */
    data class SelectMod(val name: String?) : ModsIntent

    /** Import from the bottom screen: opens the same file picker as the top screen's Import. */
    data object PickZip : ModsIntent
}

sealed interface ModsEffect {
    /** Every save asked for before Play is on disk, so the game reads the list as shown. */
    data object StartGame : ModsEffect

    data object PickZip : ModsEffect
}
