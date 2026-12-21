package jr.brian.faceship.ingame

/** The mods the game applied this run, as the bottom screen shows them. */
sealed interface ActiveMods {
    data object Loading : ActiveMods

    /** Nothing applied: none turned on, or a "Play without mods" run. */
    data object None : ActiveMods

    /** The enabled list could not be read. */
    data object Unknown : ActiveMods

    /** Folder names in load order. */
    data class On(val names: List<String>) : ActiveMods

    companion object {
        /**
         * What the game applies, as game/app's main.rs picks it: nothing with [noMods], else
         * settings.toml's [enabled] list, a name kept only when it is one folder of the mods
         * folder. A folder missing from [installed] is skipped by the game, so it is left out
         * here too; when the folder list could not be read, the enabled list is shown as it is.
         */
        fun resolve(
            noMods: Boolean,
            enabled: Result<List<String>>,
            installed: Result<List<String>>,
        ): ActiveMods {
            if (noMods) return None
            val names = enabled.getOrElse { return Unknown }.filter(::isFolderName)
            val present = installed.getOrNull()?.toSet()
            val applied = if (present == null) names else names.filter { it in present }
            return if (applied.isEmpty()) None else On(applied)
        }

        private fun isFolderName(name: String): Boolean =
            name.isNotBlank() && name != "." && name != ".." && '/' !in name && '\\' !in name
    }
}

/** The bottom screen while the game runs. */
data class InGameUiState(
    val mods: ActiveMods = ActiveMods.Loading,
    val confirmingQuit: Boolean = false,
    val quitting: Boolean = false,
)

sealed interface InGameIntent {
    data object RequestQuit : InGameIntent
    data object ConfirmQuit : InGameIntent
    data object CancelQuit : InGameIntent
}

/** The next state for [intent]; whether to quit now is [InGameUiState.quitting] turning on. */
fun InGameUiState.reduce(intent: InGameIntent): InGameUiState = when (intent) {
    InGameIntent.RequestQuit -> if (quitting) this else copy(confirmingQuit = true)
    InGameIntent.CancelQuit -> copy(confirmingQuit = false)
    InGameIntent.ConfirmQuit -> copy(confirmingQuit = false, quitting = true)
}
