package jr.brian.faceship.browse

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.mods.CoverRepository
import jr.brian.faceship.mods.GameBananaRepository
import jr.brian.faceship.mods.GbFile
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbInstallState
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbModDetails
import jr.brian.faceship.mods.InstalledMods
import jr.brian.faceship.mods.ModRepository
import jr.brian.faceship.mods.mainFiles
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * One GameBanana mod's page, the deck's look at the card focused on top, and the one install,
 * started from either and shown on both. Installed mods land in the mods folder turned off, with
 * Turn on and play offered. A mod installed already is updated in place, with its cover from the
 * page asked again, and when it is on, just Play is offered.
 */
@HiltViewModel
class ModDetailsViewModel @Inject constructor(
    private val repository: GameBananaRepository,
    private val mods: ModRepository,
    private val covers: CoverRepository = CoverRepository.None,
    private val network: NetworkStatus,
) : ViewModel() {

    private val _state = MutableStateFlow(ModDetailsUiState())
    val state: StateFlow<ModDetailsUiState> = _state.asStateFlow()

    private var loadJob: Job? = null
    private var focusJob: Job? = null
    private var installJob: Job? = null

    // Pages already loaded, so moving back over a card doesn't ask GameBanana again.
    private val pages = object : LinkedHashMap<Long, GbModDetails>(PAGES_KEPT, LOAD_FACTOR, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Long, GbModDetails>) = size > PAGES_KEPT
    }

    // What each file's list said, for the session; a failed ask is not kept, so it is asked again.
    private val contents = mutableMapOf<Long, GbFileContents>()
    private val asking = mutableSetOf<Long>()

    fun onIntent(intent: ModDetailsIntent) {
        when (intent) {
            is ModDetailsIntent.Open -> open(intent.mod)
            ModDetailsIntent.Close -> close()
            ModDetailsIntent.Retry -> _state.value.mod?.let { load(it) }
            is ModDetailsIntent.Install -> installPageFile(intent.fileId)
            ModDetailsIntent.CancelInstall -> cancelInstall()
            is ModDetailsIntent.Focus -> focus(intent.mod)
            is ModDetailsIntent.Shown -> keepFocusedIn(intent.modIds)
            ModDetailsIntent.InstallDeckCard -> installDeckCard()
            ModDetailsIntent.DismissReady -> _state.update { it.copy(readyToPlay = false, readyOn = false) }
            ModDetailsIntent.RefreshInstalled -> viewModelScope.launch { refreshInstalled() }
        }
    }

    private fun open(mod: GbMod) {
        loadJob?.cancel()
        val known = pages[mod.id]
        known?.let(::checkFiles)
        _state.update { it.copy(mod = mod, details = known, loading = false, problem = null) }
        if (known == null) load(mod)
    }

    private fun close() {
        if (_state.value.pageDownloading) cancelInstall()
        loadJob?.cancel()
        _state.update { it.copy(mod = null, details = null, loading = false, problem = null) }
    }

    private fun load(mod: GbMod) {
        loadJob?.cancel()
        _state.update { it.copy(loading = true, problem = null) }
        loadJob = viewModelScope.launch {
            fetch(
                modId = mod.id,
                onPage = { details -> _state.update { it.copy(loading = false, details = details) } },
                onProblem = { problem -> _state.update { it.copy(loading = false, problem = problem) } },
            )
        }
    }

    /** Waits for focus to settle on [mod] before asking GameBanana for its page. */
    private fun focus(mod: GbMod) {
        if (_state.value.focused?.id == mod.id) return
        focusJob?.cancel()
        val known = pages[mod.id]
        known?.let(::checkFiles)
        _state.update { it.copy(focused = mod, focusedDetails = known, focusedProblem = null) }
        if (known != null) return
        focusJob = viewModelScope.launch {
            delay(FOCUS_SETTLE_MS)
            fetch(
                modId = mod.id,
                onPage = { details -> _state.update { it.copy(focusedDetails = details) } },
                onProblem = { problem -> _state.update { it.copy(focusedProblem = problem) } },
            )
        }
    }

    /** Drops the focused card once the list no longer shows it, its page still loading included. */
    private fun keepFocusedIn(shown: Set<Long>) {
        val focused = _state.value.focused ?: return
        if (focused.id in shown) return
        focusJob?.cancel()
        _state.update { it.copy(focused = null, focusedDetails = null, focusedProblem = null) }
    }

    private suspend fun fetch(modId: Long, onPage: (GbModDetails) -> Unit, onProblem: (BrowseProblem) -> Unit) {
        if (!network.isOnline()) {
            onProblem(BrowseProblem.Offline)
            return
        }
        repository.details(modId).fold(
            onSuccess = { details ->
                pages[modId] = details
                // Marked as checking in the same frame the page shows, so Install never flashes.
                checkFiles(details)
                onPage(details)
            },
            onFailure = { onProblem(network.problemOf(it)) },
        )
    }

    /**
     * Asks GameBanana what the page's installable files hold (the top few of [mainFiles]), each once
     * a session. The deck waits [LIST_WAIT_MS] at most for an answer; a later one still blocks
     * Install. A failed ask counts as unknown: Install shows and the archive is checked after the
     * download.
     */
    private fun checkFiles(details: GbModDetails) {
        val ids = details.mainFiles().filter { it.installable }.take(FILES_CHECKED).map { it.id }
        val known = ids.filter { it in contents }.associateWith { contents.getValue(it) }
        val ask = ids.filter { it !in contents && it !in asking }
        asking += ask
        _state.update { it.copy(contents = it.contents + known, checking = it.checking + ask) }
        ask.forEach { id ->
            viewModelScope.launch {
                val wait = launch {
                    delay(LIST_WAIT_MS)
                    _state.update { it.copy(checking = it.checking - id) }
                }
                val answer = repository.fileContents(id).onSuccess { contents[id] = it }.getOrDefault(GbFileContents.Unknown)
                wait.cancel()
                asking -= id
                _state.update { it.copy(contents = it.contents + (id to answer), checking = it.checking - id) }
            }
        }
    }

    private fun installPageFile(fileId: Long) {
        val details = _state.value.details ?: return
        val file = details.files.firstOrNull { it.id == fileId } ?: return
        if (_state.value.notRiivolution(file.id)) return
        install(details, file)
    }

    private fun installDeckCard() {
        val card = _state.value.deckCard as? DeckCard.Ready ?: return
        install(card.details, card.file)
    }

    private fun install(details: GbModDetails, file: GbFile) {
        if (_state.value.installing || !file.installable) return
        _state.update {
            it.copy(
                install = InstallStatus.Downloading(file.id, 0, file.sizeBytes),
                installTarget = InstallTarget(details.id, details.name, file.name),
                readyToPlay = false,
                readyOn = false,
            )
        }
        installJob = viewModelScope.launch {
            val update = _state.value.installed.updateOf(details.id, details.name)
            repository.install(details.id, file, details.name, update)
                .catch { emit(GbInstallState.Failed(it)) }
                .collect { step ->
                    var on = false
                    // Before Installed shows, so the Loadout it leads to has the cover.
                    if (step is GbInstallState.Installed) {
                        val page = if (update != null) latest(details) else details
                        covers.saveInstalled(step.folders, details.id, page.coverUrl())
                        refreshInstalled()
                        on = update != null && allOn(step.folders)
                    }
                    val status = step.toStatus(file.id)
                    _state.update {
                        it.copy(install = status, readyToPlay = status is InstallStatus.Installed, readyOn = on)
                    }
                }
        }
    }

    /** The mod's page asked again (an update may have a new cover), else [known]. */
    private suspend fun latest(known: GbModDetails): GbModDetails =
        repository.details(known.id).getOrNull()?.also { pages[it.id] = it } ?: known

    /** Whether every one of [folders] is on; false when the list can't be read. */
    private suspend fun allOn(folders: List<String>): Boolean {
        val enabled = mods.enabledMods().getOrNull() ?: return false
        return folders.isNotEmpty() && enabled.containsAll(folders)
    }

    /** Reads which mods are installed and the GameBanana mod each came from; kept as is on failure. */
    private suspend fun refreshInstalled() {
        val folders = mods.listMods().getOrNull()?.map { it.name } ?: return
        val installed = InstalledMods(folders, covers.gameBananaIds(folders))
        _state.update { it.copy(installed = installed) }
    }

    private fun cancelInstall() {
        val running = _state.value.install as? InstallStatus.Downloading ?: return
        installJob?.cancel()
        installJob = null
        _state.update { it.copy(install = InstallStatus.Canceled(running.fileId)) }
    }

    private fun GbModDetails.coverUrl(): String? = screenshots.firstOrNull()?.let { it.largeUrl.ifBlank { it.smallUrl } }

    private fun GbInstallState.toStatus(fileId: Long): InstallStatus = when (this) {
        is GbInstallState.Downloading -> InstallStatus.Downloading(fileId, doneBytes, totalBytes)
        GbInstallState.Installing -> InstallStatus.Installing(fileId)
        is GbInstallState.Installed ->
            if (folders.isEmpty()) InstallStatus.NoMods(fileId) else InstallStatus.Installed(fileId, folders)
        is GbInstallState.Failed -> InstallStatus.Failed(fileId, network.problemOf(error))
    }

    private companion object {
        const val FOCUS_SETTLE_MS = 300L
        const val PAGES_KEPT = 32
        const val LIST_WAIT_MS = 1_500L
        const val FILES_CHECKED = 4
        const val LOAD_FACTOR = 0.75f
    }
}
