package jr.brian.faceship.browse

import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbModDetails

/** Where the install of file [fileId] is; [Idle] before the first one. */
sealed interface InstallStatus {
    val fileId: Long?

    data object Idle : InstallStatus {
        override val fileId: Long? = null
    }

    data class Downloading(override val fileId: Long, val doneBytes: Long, val totalBytes: Long) : InstallStatus {
        val progress: Float
            get() = if (totalBytes > 0) (doneBytes.toFloat() / totalBytes).coerceIn(0f, 1f) else 0f
    }

    data class Installing(override val fileId: Long) : InstallStatus
    data class Installed(override val fileId: Long, val folders: List<String>) : InstallStatus

    /** The zip installed nothing: it had no mod folders in it. */
    data class NoMods(override val fileId: Long) : InstallStatus
    data class Failed(override val fileId: Long, val problem: BrowseProblem) : InstallStatus
    data class Canceled(override val fileId: Long) : InstallStatus
}

/** The mod opened from the list ([mod], null while closed), its page once loaded, and an install. */
data class ModDetailsUiState(
    val mod: GbMod? = null,
    val details: GbModDetails? = null,
    val loading: Boolean = false,
    val problem: BrowseProblem? = null,
    val install: InstallStatus = InstallStatus.Idle,
) {
    val open: Boolean get() = mod != null
    val installing: Boolean get() = install is InstallStatus.Downloading || install is InstallStatus.Installing
}

sealed interface ModDetailsIntent {
    data class Open(val mod: GbMod) : ModDetailsIntent

    /** Back to the list; stops an install still downloading. */
    data object Close : ModDetailsIntent
    data object Retry : ModDetailsIntent
    data class Install(val fileId: Long) : ModDetailsIntent
    data object CancelInstall : ModDetailsIntent
}
