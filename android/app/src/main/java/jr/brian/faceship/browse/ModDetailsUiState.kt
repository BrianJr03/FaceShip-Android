package jr.brian.faceship.browse

import jr.brian.faceship.mods.GbFile
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbModDetails
import jr.brian.faceship.mods.InstalledMods
import jr.brian.faceship.mods.mainFiles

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

    /** The archive installed nothing: it had no mod folders in it. */
    data class NoMods(override val fileId: Long) : InstallStatus
    data class Failed(override val fileId: Long, val problem: BrowseProblem) : InstallStatus
    data class Canceled(override val fileId: Long) : InstallStatus
}

/** The mod and file the last install was started for. */
data class InstallTarget(val modId: Long, val modName: String, val fileName: String)

/**
 * The mod opened from the list ([mod], null while closed) and its page once loaded; the card
 * focused on the top screen ([focused], two screens only) and its page for the deck; and the one
 * install, started from either. [readyToPlay] offers Turn on and play until it is answered, or
 * just Play when the install updated a mod that is on already ([readyOn]). [contents] is what
 * GameBanana's list of each checked file says; [checking] the files whose list is still awaited,
 * for a moment only, after which Install shows and a late answer still counts.
 */
data class ModDetailsUiState(
    val mod: GbMod? = null,
    val details: GbModDetails? = null,
    val loading: Boolean = false,
    val problem: BrowseProblem? = null,
    val focused: GbMod? = null,
    val focusedDetails: GbModDetails? = null,
    val focusedProblem: BrowseProblem? = null,
    val install: InstallStatus = InstallStatus.Idle,
    val installTarget: InstallTarget? = null,
    val readyToPlay: Boolean = false,
    val readyOn: Boolean = false,
    val installed: InstalledMods = InstalledMods(),
    val contents: Map<Long, GbFileContents> = emptyMap(),
    val checking: Set<Long> = emptySet(),
) {
    val open: Boolean get() = mod != null

    /** GameBanana's file list says [fileId] is no Riivolution mod: an install would be refused. */
    fun notRiivolution(fileId: Long): Boolean = contents[fileId] == GbFileContents.NotRiivolution

    /** Installable here, as far as is known before the download. */
    fun installsHere(file: GbFile): Boolean = file.installable && !notRiivolution(file.id)
    val installing: Boolean get() = install is InstallStatus.Downloading || install is InstallStatus.Installing

    /** True while the open page's own mod is downloading, so Back cancels it first. */
    val pageDownloading: Boolean
        get() = install is InstallStatus.Downloading && mod != null && installTarget?.modId == mod.id

    /** The folders of the finished install, while [readyToPlay]. */
    val readyFolders: List<String>
        get() = if (readyToPlay) (install as? InstallStatus.Installed)?.folders.orEmpty() else emptyList()

    /** What the deck's Install card is for: the open page's mod, else the card focused on top. */
    val deckCard: DeckCard
        get() {
            val target = mod ?: focused ?: return DeckCard.None
            val page = if (mod != null) details else focusedDetails
            val failed = if (mod != null) problem else focusedProblem
            return when {
                page != null -> pageCard(target, page)
                failed != null -> DeckCard.Problem(target, failed)
                else -> DeckCard.Loading(target)
            }
        }

    /**
     * The installable file highest in [mainFiles] not known to be something else than a Riivolution
     * mod; Loading while one before it is still being checked (for a moment only: see [checking]).
     */
    private fun pageCard(target: GbMod, page: GbModDetails): DeckCard {
        val main = page.mainFiles()
        if (main.none { it.installable }) return DeckCard.Blocked(page, main.firstOrNull())
        for (file in main) {
            if (file.id in checking) return DeckCard.Loading(target)
            if (!notRiivolution(file.id)) return DeckCard.Ready(page, file, update = installed.has(page.id, page.name))
        }
        return DeckCard.NotRiivolution(page, main.first())
    }

    /**
     * Whether the deck's Install card shows the offer. Not in the [rail]: the showcase beside it
     * shows it full size already, so the card keeps the mod's own (installed) state.
     */
    fun deckShowsOffer(rail: Boolean): Boolean = readyToPlay && !rail

    /** What holds gamepad focus in the rail's Install card at this point of an install. */
    val deckCardFocus: DeckCardFocus
        get() = when {
            readyToPlay -> DeckCardFocus.Offer
            install is InstallStatus.Downloading -> DeckCardFocus.Cancel
            installing -> DeckCardFocus.Card
            deckCard is DeckCard.Ready -> DeckCardFocus.Install
            else -> DeckCardFocus.Card
        }
}

/**
 * Where the rail's Install card puts gamepad focus, so it never drops as the card's buttons come
 * and go: Install, Cancel while downloading, the card itself while unpacking or when it has no
 * button, and the offer once done (the showcase's first answer takes it; the rail's card does not
 * show the offer, and nothing in it follows).
 */
enum class DeckCardFocus { Install, Cancel, Card, Offer }

/** The deck's Install card for the mod in focus on the top screen. */
sealed interface DeckCard {
    data object None : DeckCard
    data class Loading(val mod: GbMod) : DeckCard
    data class Problem(val mod: GbMod, val problem: BrowseProblem) : DeckCard

    /** [file] is the main one that installs here; with [update], over the mod installed already. */
    data class Ready(val details: GbModDetails, val file: GbFile, val update: Boolean = false) : DeckCard

    /** No file installs here: [file] is the main one (its blocker says why), null when none. */
    data class Blocked(val details: GbModDetails, val file: GbFile?) : DeckCard

    /** GameBanana's list of [file] (the main one that would install) shows no Riivolution mod in it. */
    data class NotRiivolution(val details: GbModDetails, val file: GbFile) : DeckCard
}

sealed interface ModDetailsIntent {
    data class Open(val mod: GbMod) : ModDetailsIntent

    /** Back to the list; stops this page's install if it is still downloading. */
    data object Close : ModDetailsIntent
    data object Retry : ModDetailsIntent
    data class Install(val fileId: Long) : ModDetailsIntent
    data object CancelInstall : ModDetailsIntent

    /** A card took gamepad focus on the top screen: the deck loads its page after a moment. */
    data class Focus(val mod: GbMod) : ModDetailsIntent

    /** The list now shows [modIds]: a focused card left out (a new search, Riivolution only) leaves the deck. */
    data class Shown(val modIds: Set<Long>) : ModDetailsIntent

    /** The deck's Install: the main file that installs of [ModDetailsUiState.deckCard]. */
    data object InstallDeckCard : ModDetailsIntent

    /** An answer to the offer was picked: it goes away. */
    data object DismissReady : ModDetailsIntent

    /** Discover showed: reads which mods are installed again, for Update and the Installed badges. */
    data object RefreshInstalled : ModDetailsIntent
}
