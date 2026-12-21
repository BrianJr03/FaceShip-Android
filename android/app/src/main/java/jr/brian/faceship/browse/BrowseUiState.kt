package jr.brian.faceship.browse

import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbSort

/** Why a GameBanana call failed: no connection, or GameBanana's (English) reason. */
sealed interface BrowseProblem {
    data object Offline : BrowseProblem
    data class Error(val reason: String) : BrowseProblem
}

sealed interface BrowseStatus {
    data object Loading : BrowseStatus
    data object Ready : BrowseStatus
    data object Empty : BrowseStatus

    /** One or two letters: GameBanana's search needs at least [SEARCH_MIN_LETTERS]. */
    data object TooShort : BrowseStatus
    data class Failed(val problem: BrowseProblem) : BrowseStatus
}

/**
 * The GameBanana list: [query] as typed, [mods] for [searchedQuery] (blank: every mod in [sort]
 * order), and the next page's state.
 */
data class BrowseUiState(
    val query: String = "",
    val searchedQuery: String = "",
    val sort: GbSort = GbSort.MostDownloaded,
    val mods: List<GbMod> = emptyList(),
    val total: Long = 0,
    val complete: Boolean = false,
    val status: BrowseStatus = BrowseStatus.Loading,
    val loadingMore: Boolean = false,
    val moreProblem: BrowseProblem? = null,
)

sealed interface BrowseIntent {
    data class QueryChanged(val query: String) : BrowseIntent
    data object Search : BrowseIntent
    data object LoadMore : BrowseIntent

    /** Runs the failed search again, or the failed next page. */
    data object Retry : BrowseIntent

    /** Empties the query and goes back to the whole list in the current order. */
    data object ClearSearch : BrowseIntent

    /** Empties the query and shows the whole list in [sort] order (the deck's chips). */
    data class ShowAll(val sort: GbSort) : BrowseIntent
}

const val SEARCH_MIN_LETTERS = 3
