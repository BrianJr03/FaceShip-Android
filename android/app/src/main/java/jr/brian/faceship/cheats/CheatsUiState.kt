package jr.brian.faceship.cheats

import androidx.compose.runtime.Immutable

@Immutable
data class CheatsUiState(
    /** True until the first look at the game and its codes. */
    val loading: Boolean = true,
    /** The installed game's ID; null when no game is installed, and import is off. */
    val gameId: String? = null,
    val codes: List<CheatCode> = emptyList(),
    /** Whether the game library runs the codes; [CheatsLibrary.Outdated] shows a note to build the game again. */
    val library: CheatsLibrary = CheatsLibrary.Unknown,
    val importing: Boolean = false,
    val message: CheatsMessage? = null,
    /** Remove all was pressed once; the next press removes every code. */
    val confirmRemoveAll: Boolean = false,
    /** The code whose Remove was pressed once; the next press removes it. */
    val confirmRemove: String? = null,
) {
    val canImport: Boolean get() = !loading && gameId != null && !importing

    val enabledCount: Int get() = codes.count { it.enabled }

    val libraryOutdated: Boolean get() = library == CheatsLibrary.Outdated
}

/** One message at a time, over the list until dismissed or replaced. */
@Immutable
sealed interface CheatsMessage {
    /**
     * [added] codes were read from the file. [otherGameId] when the file names a game other than
     * the installed one: the codes may not work with it.
     */
    data class Imported(val added: Int, val otherGameId: String? = null) : CheatsMessage

    /** The file had no codes the parser could read. */
    data object ImportEmpty : CheatsMessage

    /** [reason] is the Rust side's or the system's English text. */
    data class ImportFailed(val reason: String?) : CheatsMessage

    data class SaveFailed(val reason: String?) : CheatsMessage

    data class LoadFailed(val reason: String?) : CheatsMessage
}

sealed interface CheatsIntent {
    data object Refresh : CheatsIntent

    /** The game files or library may have changed: reads again if the tab has loaded before. */
    data object GameChanged : CheatsIntent

    /** Opens the system file picker, from either screen. */
    data object PickFile : CheatsIntent

    /** [uri] is the content URI the file picker returned. */
    data class Import(val uri: String) : CheatsIntent

    data class Toggle(val name: String) : CheatsIntent

    /** First press asks again; the second removes [name]. */
    data class Remove(val name: String) : CheatsIntent

    /** First press asks again; the second removes every code. */
    data object RemoveAll : CheatsIntent

    data object DismissMessage : CheatsIntent
}

sealed interface CheatsEffect {
    data object PickFile : CheatsEffect
}
