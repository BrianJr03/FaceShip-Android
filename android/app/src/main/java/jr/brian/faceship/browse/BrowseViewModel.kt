package jr.brian.faceship.browse

import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.mods.GameBananaRepository
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.RiivolutionCheck
import jr.brian.faceship.settings.SettingsRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * GameBanana's mods for the typed query, a page at a time. Opens on the most downloaded (the
 * deck's chips switch to the newest, or narrow it to a category); a new search drops the one
 * still running. While offline shows, the network coming back retries once.
 *
 * With Riivolution only (remembered in the settings), each listed mod is checked through
 * [RiivolutionCheck] in list order. A next page waits until the mods listed so far are checked,
 * then loads by itself while fewer than [ENOUGH_CARDS] cards show, [AUTO_PAGES] pages at most in a
 * row. A new list stops the checks of the old one; turned off, nothing more is asked.
 */
@HiltViewModel
class BrowseViewModel @Inject constructor(
    private val repository: GameBananaRepository,
    private val network: NetworkStatus,
    private val settings: SettingsRepository,
    private val checker: RiivolutionCheck,
) : ViewModel() {

    private val _state = MutableStateFlow(BrowseUiState())
    val state: StateFlow<BrowseUiState> = _state.asStateFlow()

    private var job: Job? = null
    private var categoriesJob: Job? = null
    private var page = 0

    private var checks = newChecks()

    // A next page asked for while checks ran, loaded once they are done.
    private var moreWanted = false
    private var autoPages = 0

    init {
        search("")
        loadCategories()
        viewModelScope.launch { retryWhenBackOnline() }
        viewModelScope.launch {
            settings.settings.map { it.discoverRiivolutionOnly }.distinctUntilChanged().collect(::applyRiivolutionOnly)
        }
    }

    /** Without categories the row stays hidden, so a failure is only tried again with [retry]. */
    private fun loadCategories() {
        if (categoriesJob?.isActive == true || _state.value.categories.isNotEmpty()) return
        categoriesJob = viewModelScope.launch {
            repository.categories().onSuccess { categories -> _state.update { it.copy(categories = categories) } }
        }
    }

    fun onIntent(intent: BrowseIntent) {
        when (intent) {
            is BrowseIntent.QueryChanged -> _state.update { it.copy(query = intent.query) }
            BrowseIntent.Search -> search(_state.value.query.trim())
            BrowseIntent.LoadMore -> loadMore()
            BrowseIntent.Retry -> retry()
            BrowseIntent.ClearSearch -> {
                _state.update { it.copy(query = "") }
                search("")
            }
            is BrowseIntent.ShowAll -> {
                _state.update { it.copy(query = "", sort = intent.sort) }
                search("")
            }
            is BrowseIntent.PickCategory -> {
                _state.update { it.copy(categoryId = intent.categoryId.takeUnless { id -> id == it.categoryId }) }
                search(_state.value.searchedQuery)
            }
            BrowseIntent.ToggleRiivolutionOnly -> toggleRiivolutionOnly()
        }
    }

    private fun toggleRiivolutionOnly() {
        val on = !_state.value.riivolutionOnly
        applyRiivolutionOnly(on)
        viewModelScope.launch {
            settings.setDiscoverRiivolutionOnly(on).onFailure { Log.w(TAG, "Riivolution only not saved", it) }
        }
    }

    private fun applyRiivolutionOnly(on: Boolean) {
        if (_state.value.riivolutionOnly == on) return
        _state.update { it.copy(riivolutionOnly = on) }
        if (on) {
            autoPages = 0
            checkListed()
        } else {
            stopChecks()
            // A page held back for the checks loads now, as it would have without the filter.
            if (moreWanted) {
                moreWanted = false
                loadMore()
            }
        }
    }

    private fun newChecks(): CoroutineScope =
        CoroutineScope(viewModelScope.coroutineContext + SupervisorJob(viewModelScope.coroutineContext[Job]))

    private fun stopChecks() {
        checks.cancel()
        checks = newChecks()
    }

    /** Checks each listed mod not known yet, in list order; answers had this session apply at once. */
    private fun checkListed() {
        val current = _state.value
        if (!current.riivolutionOnly) return
        val unchecked = current.mods.filter { it.id !in current.riivolution }
        val known = unchecked.mapNotNull { mod -> checker.known(mod.id)?.let { mod.id to it } }.toMap()
        if (known.isNotEmpty()) _state.update { it.copy(riivolution = it.riivolution + known) }
        unchecked.filterNot { it.id in known }.forEach(::check)
        continueAfterChecks()
    }

    private fun check(mod: GbMod) {
        checks.launch {
            // A failure counts as unknown for this list only: a new list asks again.
            val answer = checker.check(mod.id).getOrDefault(GbFileContents.Unknown)
            _state.update { state ->
                if (state.mods.none { it.id == mod.id }) return@update state
                state.copy(riivolution = state.riivolution + (mod.id to answer))
            }
            continueAfterChecks()
        }
    }

    /** Once every listed mod is checked: the page asked for meanwhile, or the next while too few show. */
    private fun continueAfterChecks() {
        val current = _state.value
        if (!current.riivolutionOnly || current.checksPending) return
        when {
            moreWanted -> {
                moreWanted = false
                loadMore()
            }
            current.shownMods.size < ENOUGH_CARDS && autoPages < AUTO_PAGES && canLoadMore(current) -> {
                autoPages++
                loadMore()
            }
        }
    }

    private fun canLoadMore(state: BrowseUiState): Boolean =
        state.status == BrowseStatus.Ready && !state.complete && !state.loadingMore && state.moreProblem == null

    private fun search(query: String) {
        job?.cancel()
        stopChecks()
        moreWanted = false
        autoPages = 0
        page = 0
        if (query.isNotEmpty() && query.length < SEARCH_MIN_LETTERS) {
            _state.update {
                it.copy(
                    searchedQuery = query,
                    mods = emptyList(),
                    riivolution = emptyMap(),
                    total = 0,
                    status = BrowseStatus.TooShort,
                )
            }
            return
        }
        _state.update {
            it.copy(
                searchedQuery = query,
                mods = emptyList(),
                riivolution = emptyMap(),
                total = 0,
                complete = false,
                status = BrowseStatus.Loading,
                loadingMore = false,
                moreProblem = null,
            )
        }
        job = viewModelScope.launch {
            if (!network.isOnline()) {
                _state.update { it.copy(status = BrowseStatus.Failed(BrowseProblem.Offline)) }
                return@launch
            }
            repository.search(query, FIRST_PAGE, _state.value.sort, _state.value.categoryId).fold(
                onSuccess = { result ->
                    page = FIRST_PAGE
                    _state.update {
                        it.copy(
                            mods = result.mods,
                            total = result.total,
                            complete = result.complete || result.mods.isEmpty(),
                            status = if (result.mods.isEmpty()) BrowseStatus.Empty else BrowseStatus.Ready,
                        )
                    }
                    checkListed()
                },
                onFailure = { error ->
                    _state.update { it.copy(status = BrowseStatus.Failed(network.problemOf(error))) }
                },
            )
        }
    }

    private fun loadMore() {
        val current = _state.value
        if (current.status != BrowseStatus.Ready || current.complete || current.loadingMore) return
        if (current.moreProblem != null) return
        if (current.checksPending) {
            moreWanted = true
            return
        }
        val query = current.searchedQuery
        _state.update { it.copy(loadingMore = true) }
        job = viewModelScope.launch {
            repository.search(query, page + 1, current.sort, current.categoryId).fold(
                onSuccess = { result ->
                    page += 1
                    _state.update { state ->
                        val known = state.mods.mapTo(HashSet()) { it.id }
                        val added = result.mods.filterNot { it.id in known }
                        state.copy(
                            mods = state.mods + added,
                            total = result.total,
                            complete = result.complete || result.mods.isEmpty(),
                            loadingMore = false,
                        )
                    }
                    checkListed()
                },
                onFailure = { error ->
                    _state.update { it.copy(loadingMore = false, moreProblem = network.problemOf(error)) }
                },
            )
        }
    }

    private fun retry() {
        loadCategories()
        val current = _state.value
        when {
            current.status is BrowseStatus.Failed -> search(current.searchedQuery)
            current.moreProblem != null -> {
                _state.update { it.copy(moreProblem = null) }
                loadMore()
            }
        }
    }

    /**
     * Listens only while offline shows. The callback must agree with [NetworkStatus.isOnline], which
     * the search checks first, so a disagreement waits for the next change instead of looping.
     */
    private suspend fun retryWhenBackOnline() {
        _state.map { it.offlineShowing }.distinctUntilChanged().collectLatest { offline ->
            if (!offline) return@collectLatest
            network.onlineChanges().firstOrNull { it && network.isOnline() } ?: return@collectLatest
            retry()
        }
    }

    private val BrowseUiState.offlineShowing: Boolean
        get() = status == BrowseStatus.Failed(BrowseProblem.Offline) || moreProblem == BrowseProblem.Offline

    private companion object {
        const val FIRST_PAGE = 1
        const val TAG = "FaceShip"

        /** About two rows of the top screen's grid. */
        const val ENOUGH_CARDS = 12
        const val AUTO_PAGES = 5
    }
}
