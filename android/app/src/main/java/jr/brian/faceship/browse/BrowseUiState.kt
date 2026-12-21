package jr.brian.faceship.browse

import jr.brian.faceship.mods.GbCategory
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbSort

/** Why a GameBanana call failed: no connection, or GameBanana's (English) reason. */
sealed interface BrowseProblem {
    data object Offline : BrowseProblem
    data class Error(val reason: String?) : BrowseProblem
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
 * order) in [categoryId] when one is picked, and the next page's state. With [riivolutionOnly],
 * [riivolution] holds what was found for each listed mod so far (missing: not checked yet) and
 * [shownMods] leaves out the ones that are no Riivolution mod.
 */
data class BrowseUiState(
    val query: String = "",
    val searchedQuery: String = "",
    val sort: GbSort = GbSort.MostDownloaded,
    val categories: List<GbCategory> = emptyList(),
    val categoryId: Long? = null,
    val mods: List<GbMod> = emptyList(),
    val total: Long = 0,
    val complete: Boolean = false,
    val status: BrowseStatus = BrowseStatus.Loading,
    val loadingMore: Boolean = false,
    val moreProblem: BrowseProblem? = null,
    val riivolutionOnly: Boolean = false,
    val riivolution: Map<Long, GbFileContents> = emptyMap(),
) {
    /** The cards the grid shows. */
    val shownMods: List<GbMod> =
        if (riivolutionOnly) mods.filterNot { riivolution[it.id] == GbFileContents.NotRiivolution } else mods

    /** The count the header shows: GameBanana's total, or the cards left when the filter is on. */
    val resultCount: Int
        get() = if (riivolutionOnly) shownMods.size else total.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()

    /** Shown with a Not checked yet tag: nothing is known of its files yet (or GameBanana listed none). */
    fun notChecked(modId: Long): Boolean =
        riivolutionOnly && riivolution[modId].let { it == null || it == GbFileContents.Unknown }

    /** Some listed mod is still being checked. */
    val checksPending: Boolean
        get() = riivolutionOnly && mods.any { it.id !in riivolution }

    /** Mods were listed, but the filter hides every one of them. */
    val allHidden: Boolean
        get() = status == BrowseStatus.Ready && mods.isNotEmpty() && shownMods.isEmpty()

    /** Filtering by category only helps when at least two have mods. */
    val showCategories: Boolean
        get() = categories.size >= MIN_CATEGORIES
}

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

    /** Narrows the list (and the search) to [categoryId]; the one already picked clears it. */
    data class PickCategory(val categoryId: Long) : BrowseIntent

    /** Turns Riivolution only on or off (remembered in the settings). */
    data object ToggleRiivolutionOnly : BrowseIntent
}

const val SEARCH_MIN_LETTERS = 3
private const val MIN_CATEGORIES = 2
