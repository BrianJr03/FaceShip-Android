package jr.brian.faceship.loadouts

import androidx.compose.runtime.Immutable

@Immutable
data class LoadoutsUiState(
    /** True until the saved loadouts are first read. */
    val loading: Boolean = true,
    val loadouts: List<Loadout> = emptyList(),
    /** The loadout last saved or switched to, preferred when two match the list. */
    val activeId: String? = null,
    /** The saved loadouts show under the picker. */
    val expanded: Boolean = false,
    val editor: LoadoutEditor? = null,
    val notice: LoadoutNotice? = null,
) {
    /** A name is being typed (new or rename): the deck gives the whole panel to the editor. */
    val naming: Boolean
        get() = editor is LoadoutEditor.New || editor is LoadoutEditor.Rename

    /**
     * The saved loadout the mod list matches ([enabled] in load order, against the [installed]
     * folders), or null when it differs from every one: unsaved changes.
     */
    fun current(enabled: List<String>, installed: Collection<String>): Loadout? {
        val matches = loadouts.filter { it.applied(installed) == enabled }
        return matches.firstOrNull { it.id == activeId } ?: matches.firstOrNull()
    }
}

/** What the picker is asking the player for. */
sealed interface LoadoutEditor {
    /** A name for the current list as a new loadout. */
    data object New : LoadoutEditor

    data class Rename(val id: String, val name: String) : LoadoutEditor

    data class ConfirmDelete(val id: String, val name: String) : LoadoutEditor
}

sealed interface LoadoutNotice {
    data class NameTaken(val name: String) : LoadoutNotice

    data object SaveFailed : LoadoutNotice
}

sealed interface LoadoutsIntent {
    data object ToggleList : LoadoutsIntent

    data object StartNew : LoadoutsIntent

    data class StartRename(val id: String) : LoadoutsIntent

    data class StartDelete(val id: String) : LoadoutsIntent

    data object CancelEdit : LoadoutsIntent

    /** Saves [mods] (the list that is on now, in load order) as [name]. */
    data class Create(val name: String, val mods: List<String>) : LoadoutsIntent

    data class Rename(val id: String, val name: String) : LoadoutsIntent

    data class Delete(val id: String) : LoadoutsIntent

    data class Switch(val id: String) : LoadoutsIntent

    data object DismissNotice : LoadoutsIntent
}

sealed interface LoadoutsEffect {
    /** Turn on [mods] in this order; the mods list skips any no longer installed. */
    data class Apply(val mods: List<String>) : LoadoutsEffect
}
