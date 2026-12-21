package jr.brian.faceship.browse

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.mods.GameBananaRepository
import kotlinx.coroutines.Job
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
 */
@HiltViewModel
class BrowseViewModel @Inject constructor(
    private val repository: GameBananaRepository,
    private val network: NetworkStatus,
) : ViewModel() {

    private val _state = MutableStateFlow(BrowseUiState())
    val state: StateFlow<BrowseUiState> = _state.asStateFlow()

    private var job: Job? = null
    private var categoriesJob: Job? = null
    private var page = 0

    init {
        search("")
        loadCategories()
        viewModelScope.launch { retryWhenBackOnline() }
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
        }
    }

    private fun search(query: String) {
        job?.cancel()
        page = 0
        if (query.isNotEmpty() && query.length < SEARCH_MIN_LETTERS) {
            _state.update { it.copy(searchedQuery = query, mods = emptyList(), total = 0, status = BrowseStatus.TooShort) }
            return
        }
        _state.update {
            it.copy(
                searchedQuery = query,
                mods = emptyList(),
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
    }
}
