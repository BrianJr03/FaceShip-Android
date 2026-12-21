package jr.brian.faceship.browse

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridItemScope
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbSort
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.failureReasonText
import jr.brian.faceship.ui.focus.FocusRoom
import jr.brian.faceship.ui.focus.LocalFocusRoom
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.focus.clipBelowStatusBar
import jr.brian.faceship.ui.focus.fsScreenPadding
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filter

/** Card width in [jr.brian.faceship.ui.theme.FsSpacing.xxxl] steps: the grid fits as many as it can. */
internal const val CARD_WIDTH_STEPS = 5

/** The next page loads when focus or scrolling gets this close to the end. */
private const val LOAD_AHEAD = 4
private const val NOT_NEAR_END = -1

private const val KEY_SEARCH = "search"
private const val KEY_FILTERS = "filters"
private const val KEY_HEADER = "header"
private const val KEY_STATUS = "status"
private const val KEY_FOOTER = "footer"

/**
 * Search on top (focused on entry), then the results as cards, a page at a time. Without
 * [showSearch] (the deck searches) the grid fills the screen, [deckHintRes] says where the deck
 * is, and its first card takes focus each time a new list arrives; [onFocusMod] hears which card
 * has focus. [restoreFocusTo] names the card to focus when coming back from it; [onFocusRestored]
 * clears it. With [gamepadFilters] (the deck is touch only) the sort and category chips show above
 * the header for the D-pad too. Cards [isInstalled] says yes to show an Installed badge. When
 * Riivolution only hides the card with focus, focus moves to its neighbor before it goes.
 */
@Composable
fun BrowseScreen(
    state: BrowseUiState,
    onIntent: (BrowseIntent) -> Unit,
    onOpen: (GbMod) -> Unit,
    modifier: Modifier = Modifier,
    gridState: LazyGridState = rememberLazyGridState(),
    restoreFocusTo: Long? = null,
    onFocusRestored: () -> Unit = {},
    showSearch: Boolean = true,
    onFocusMod: (GbMod) -> Unit = {},
    @StringRes deckHintRes: Int = R.string.discover_deck_hint,
    gamepadFilters: Boolean = false,
    isInstalled: (GbMod) -> Boolean = { false },
) {
    val searchFocus = remember { FocusRequester() }
    val firstCardFocus = remember { FocusRequester() }
    var focusedId by remember { mutableStateOf<Long?>(null) }
    var moveFocusTo by remember { mutableStateOf<Long?>(null) }
    // The card to come back to is kept too, should it have been hidden while its page showed.
    val cards = cardsOf(state, focusedId ?: restoreFocusTo)
    val firstId = cards.firstOrNull()?.id
    val hidingFocused = focusedId?.takeIf { id -> state.shownMods.none { it.id == id } && cards.any { it.id == id } }
    LaunchedEffect(hidingFocused) {
        moveFocusTo = hidingFocused?.let { id ->
            neighborOf(cards.map { it.id }, id, state.shownMods.mapTo(HashSet()) { it.id })
        }
    }
    // A new list (its first mod) or cards showing again; not a card hidden under the first.
    val newList = state.mods.firstOrNull()?.id to (firstId != null)
    LaunchedEffect(showSearch, if (showSearch) null else newList) {
        if (restoreFocusTo != null) return@LaunchedEffect
        if (!showSearch && firstId == null) return@LaunchedEffect
        // The grid composes its items at layout, after this effect starts.
        withFrameNanos { }
        if (!showSearch) gridState.scrollToItem(0)
        runCatching { (if (showSearch) searchFocus else firstCardFocus).requestFocus() }
    }
    LoadMoreEffect(gridState = gridState, onIntent = onIntent)
    val filters = showSearch || gamepadFilters
    val firstRoom = firstRowRoom(
        state = state,
        firstId = firstId,
        showSearch = showSearch,
        filters = filters,
        gridState = gridState,
    )
    NebulaBackground(modifier = modifier.fillMaxSize()) {
        LazyVerticalGrid(
            columns = GridCells.Adaptive(FsTheme.spacing.xxxl * CARD_WIDTH_STEPS),
            state = gridState,
            contentPadding = fsScreenPadding(),
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            modifier = Modifier.fillMaxSize().clipBelowStatusBar(),
        ) {
            if (showSearch) {
                fullWidth(KEY_SEARCH, firstRoom.heights) {
                    SearchRow(state = state, onIntent = onIntent, focusRequester = searchFocus)
                }
            }
            if (filters) {
                fullWidth(KEY_FILTERS, firstRoom.heights) { GamepadFilters(state = state, onIntent = onIntent) }
            }
            fullWidth(KEY_HEADER, firstRoom.heights) { ResultsHeader(state = state, deckHintRes = deckHintRes.takeUnless { showSearch }) }
            statusItem(state = state, onIntent = onIntent, heights = firstRoom.heights, cardFocused = focusedId != null)
            items(cards, key = { it.id }) { mod ->
                CompositionLocalProvider(LocalFocusRoom provides firstRoom.roomFor(mod.id)) {
                    RestorableCard(
                        mod = mod,
                        restore = mod.id == restoreFocusTo || mod.id == moveFocusTo,
                        onOpen = { onOpen(mod) },
                        onFocusRestored = {
                            if (mod.id == restoreFocusTo) onFocusRestored()
                            if (mod.id == moveFocusTo) moveFocusTo = null
                        },
                        onFocusChange = { focused ->
                            if (focused) {
                                focusedId = mod.id
                                onFocusMod(mod)
                            } else if (focusedId == mod.id) {
                                focusedId = null
                            }
                        },
                        focusRequester = if (mod.id == firstId) firstCardFocus else null,
                        installed = isInstalled(mod),
                        notChecked = state.notChecked(mod.id),
                    )
                }
            }
            if (state.status == BrowseStatus.Ready && !state.noneLeft) {
                fullWidth(KEY_FOOTER) { ResultsFooter(state = state, onIntent = onIntent) }
            }
        }
    }
}

/** A full-width item; with [heights] it records its height there, as one of the items above the cards. */
private fun LazyGridScope.fullWidth(
    key: String,
    heights: MutableMap<String, Int>? = null,
    content: @Composable LazyGridItemScope.() -> Unit,
) {
    item(key = key, span = { GridItemSpan(maxLineSpan) }) {
        if (heights == null) {
            content()
        } else {
            val scope = this
            Box(modifier = Modifier.onSizeChanged { heights[key] = it.height }) { scope.content() }
        }
    }
}

/**
 * The [LocalFocusRoom] for the cards: the first row asks for the items above it ([heights], kept
 * for each lead item even while it is scrolled out) so focusing it scrolls the grid fully to the
 * top, with the header in view.
 */
private class FirstRowRoom(
    val heights: MutableMap<String, Int>,
    private val firstRow: Set<Any>,
    private val above: FocusRoom,
) {
    fun roomFor(id: Long): FocusRoom = if (id in firstRow) above else NO_ROOM
}

private val NO_ROOM = FocusRoom()

@Composable
private fun firstRowRoom(
    state: BrowseUiState,
    firstId: Long?,
    showSearch: Boolean,
    filters: Boolean,
    gridState: LazyGridState,
): FirstRowRoom {
    val heights = remember { mutableStateMapOf<String, Int>() }
    val firstRow by remember(gridState, firstId) {
        derivedStateOf { firstRowKeys(gridState.layoutInfo.visibleItemsInfo.map { it.key to it.row }, firstId) }
    }
    val leads = buildList {
        if (showSearch) add(KEY_SEARCH)
        if (filters) add(KEY_FILTERS)
        add(KEY_HEADER)
        if (state.status != BrowseStatus.Ready || state.noneLeft) add(KEY_STATUS)
    }
    val gap = FsTheme.spacing.md
    val above = with(LocalDensity.current) { leads.sumOf { heights[it] ?: 0 }.toDp() } + gap * leads.size
    return FirstRowRoom(heights = heights, firstRow = firstRow, above = FocusRoom(above = above))
}

/** The keys in the same grid row as [firstKey], from each visible item's key and row. */
internal fun firstRowKeys(rows: List<Pair<Any, Int>>, firstKey: Any?): Set<Any> {
    val row = rows.firstOrNull { it.first == firstKey }?.second ?: return emptySet()
    return rows.filter { it.second == row }.mapTo(mutableSetOf()) { it.first }
}

@Composable
private fun LoadMoreEffect(gridState: LazyGridState, onIntent: (BrowseIntent) -> Unit) {
    val currentOnIntent = rememberUpdatedState(onIntent)
    LaunchedEffect(gridState) {
        snapshotFlow {
            val info = gridState.layoutInfo
            val last = info.visibleItemsInfo.lastOrNull()?.index ?: return@snapshotFlow NOT_NEAR_END
            // The item count, so each page that lands still near the end asks for the next.
            if (last >= info.totalItemsCount - LOAD_AHEAD) info.totalItemsCount else NOT_NEAR_END
        }
            .distinctUntilChanged()
            .filter { it != NOT_NEAR_END }
            .collect { currentOnIntent.value(BrowseIntent.LoadMore) }
    }
}

@Composable
private fun RestorableCard(
    mod: GbMod,
    restore: Boolean,
    onOpen: () -> Unit,
    onFocusRestored: () -> Unit,
    onFocusChange: (Boolean) -> Unit,
    focusRequester: FocusRequester?,
    installed: Boolean,
    notChecked: Boolean,
) {
    val requester = remember { FocusRequester() }
    LaunchedEffect(restore) {
        if (restore) {
            runCatching { requester.requestFocus() }
            onFocusRestored()
        }
    }
    GbModCard(
        mod = mod,
        onOpen = onOpen,
        modifier = Modifier
            .focusRequester(requester)
            .then(focusRequester?.let { Modifier.focusRequester(it) } ?: Modifier)
            .onFocusChanged { onFocusChange(it.hasFocus) },
        installed = installed,
        notChecked = notChecked,
    )
}

@Composable
private fun SearchRow(
    state: BrowseUiState,
    onIntent: (BrowseIntent) -> Unit,
    focusRequester: FocusRequester,
    modifier: Modifier = Modifier,
) {
    Row(
        // Its clearance above is the grid's top padding, so focus here scrolls the grid fully up.
        modifier = modifier.fillMaxWidth().bringIntoViewOnFocus(),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        GamepadSearchField(
            value = state.query,
            onValueChange = { onIntent(BrowseIntent.QueryChanged(it)) },
            onSearch = { onIntent(BrowseIntent.Search) },
            onClear = { onIntent(BrowseIntent.ClearSearch) },
            focusRequester = focusRequester,
            modifier = Modifier.weight(1f),
        )
        FsButton(
            text = stringResource(R.string.browse_search),
            onClick = { onIntent(BrowseIntent.Search) },
            style = FsButtonStyle.Secondary,
        )
    }
}

/**
 * The sort chips and Riivolution only, then the categories (when there are enough), in one row
 * the D-pad reaches.
 */
@Composable
private fun GamepadFilters(state: BrowseUiState, onIntent: (BrowseIntent) -> Unit, modifier: Modifier = Modifier) {
    CategoryChips(
        categories = if (state.showCategories) state.categories else emptyList(),
        selectedId = state.categoryId,
        onPick = { onIntent(BrowseIntent.PickCategory(it)) },
        modifier = modifier,
        gamepad = true,
        leading = {
            SortChipItems(state = state, onIntent = onIntent, gamepad = true)
            RiivolutionOnlyChip(state = state, onIntent = onIntent, gamepad = true)
        },
    )
}

/** What the grid shows, with [deckHintRes] saying where to search when the deck does it. */
@Composable
private fun ResultsHeader(state: BrowseUiState, @StringRes deckHintRes: Int?, modifier: Modifier = Modifier) {
    val category = state.categories.firstOrNull { it.id == state.categoryId }?.name
    val text = when {
        state.searchedQuery.isEmpty() -> sortTitle(state.sort, category)
        state.status == BrowseStatus.Ready -> {
            val count = state.resultCount
            if (category == null) {
                pluralStringResource(R.plurals.browse_results, count, count, state.searchedQuery)
            } else {
                pluralStringResource(R.plurals.browse_results_in, count, count, state.searchedQuery, category)
            }
        }
        else -> null
    }
    Row(
        modifier = modifier.fillMaxWidth().padding(top = FsTheme.spacing.sm),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = text.orEmpty(),
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        if (deckHintRes != null) {
            Text(
                text = stringResource(deckHintRes),
                style = FsTheme.typography.label,
                color = FsTheme.colors.textSecondary,
            )
        }
    }
}

/** "Most downloaded" or "Newest" on GameBanana, in the picked [category] when there is one. */
@Composable
private fun sortTitle(sort: GbSort, category: String?): String = when {
    category == null && sort == GbSort.Newest -> stringResource(R.string.discover_newest)
    category == null -> stringResource(R.string.browse_most_downloaded)
    sort == GbSort.Newest -> stringResource(R.string.discover_newest_in, category)
    else -> stringResource(R.string.browse_most_downloaded_in, category)
}

/** The whole list is in and Riivolution only hides every mod of it. */
private val BrowseUiState.noneLeft: Boolean
    get() = allHidden && complete

private fun LazyGridScope.statusItem(
    state: BrowseUiState,
    onIntent: (BrowseIntent) -> Unit,
    heights: MutableMap<String, Int>,
    cardFocused: Boolean,
) {
    when (val status = state.status) {
        BrowseStatus.Ready -> if (state.noneLeft) {
            fullWidth(KEY_STATUS, heights) { NoRiivolutionState(onIntent = onIntent, takeFocus = cardFocused) }
        }
        BrowseStatus.Loading -> fullWidth(KEY_STATUS, heights) { LoadingRow(stringResource(R.string.browse_loading)) }
        BrowseStatus.TooShort -> fullWidth(KEY_STATUS, heights) {
            StatusBanner(
                tone = StatusTone.Info,
                message = pluralStringResource(R.plurals.browse_too_short, SEARCH_MIN_LETTERS, SEARCH_MIN_LETTERS),
            )
        }
        BrowseStatus.Empty -> fullWidth(KEY_STATUS, heights) {
            EmptyState(
                title = stringResource(R.string.browse_empty_title),
                message = stringResource(R.string.browse_empty_message),
            )
        }
        is BrowseStatus.Failed -> fullWidth(KEY_STATUS, heights) {
            ProblemState(problem = status.problem, onRetry = { onIntent(BrowseIntent.Retry) })
        }
    }
}

/** Offline or a GameBanana error, with Try again (which takes focus when it shows). */
@Composable
fun ProblemState(problem: BrowseProblem, onRetry: () -> Unit, modifier: Modifier = Modifier) {
    val retryFocus = remember { FocusRequester() }
    LaunchedEffect(problem) { runCatching { retryFocus.requestFocus() } }
    EmptyState(
        title = stringResource(
            if (problem is BrowseProblem.Offline) R.string.browse_offline_title else R.string.browse_error_title,
        ),
        message = when (problem) {
            BrowseProblem.Offline -> stringResource(R.string.browse_offline_message)
            is BrowseProblem.Error -> stringResource(R.string.browse_error_message, failureReasonText(problem.reason))
        },
        modifier = modifier.fillMaxWidth(),
        action = {
            FsButton(
                text = stringResource(R.string.action_try_again),
                onClick = onRetry,
                modifier = Modifier.focusRequester(retryFocus),
            )
        },
    )
}

@Composable
private fun ResultsFooter(state: BrowseUiState, onIntent: (BrowseIntent) -> Unit, modifier: Modifier = Modifier) {
    val problem = state.moreProblem
    when {
        problem != null -> StatusBanner(
            tone = StatusTone.Error,
            message = stringResource(
                if (problem is BrowseProblem.Offline) R.string.browse_more_offline else R.string.browse_more_failed,
            ),
            modifier = modifier,
            action = {
                FsButton(
                    text = stringResource(R.string.action_try_again),
                    onClick = { onIntent(BrowseIntent.Retry) },
                    style = FsButtonStyle.Secondary,
                )
            },
        )
        state.complete -> Text(
            text = stringResource(R.string.browse_end),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textTertiary,
            modifier = modifier.padding(vertical = FsTheme.spacing.lg),
        )
        else -> LoadingRow(stringResource(R.string.browse_loading_more), modifier = modifier)
    }
}

@Composable
fun LoadingRow(text: String, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(vertical = FsTheme.spacing.lg),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CircularProgressIndicator(color = FsTheme.colors.accent, strokeWidth = FsTheme.focus.ringWidth)
        Text(text = text, style = FsTheme.typography.body, color = FsTheme.colors.textSecondary)
    }
}

@FsPreviews
@Composable
private fun BrowseScreenResultsPreview() {
    FsTheme {
        val author = stringResource(R.string.preview_gb_author)
        val category = stringResource(R.string.preview_gb_category)
        BrowseScreen(
            state = BrowseUiState(
                query = stringResource(R.string.preview_gb_query),
                searchedQuery = stringResource(R.string.preview_gb_query),
                mods = listOf(
                    previewMod(1, stringResource(R.string.preview_mod_name), author, category),
                    previewMod(2, stringResource(R.string.preview_mod_name_2), author, category),
                    previewMod(3, stringResource(R.string.preview_mod_name_3), author, category),
                ),
                total = 3,
                complete = true,
                status = BrowseStatus.Ready,
            ),
            onIntent = {},
            onOpen = {},
        )
    }
}

@FsPreviews
@Composable
private fun BrowseScreenOfflinePreview() {
    FsTheme {
        BrowseScreen(
            state = BrowseUiState(status = BrowseStatus.Failed(BrowseProblem.Offline)),
            onIntent = {},
            onOpen = {},
        )
    }
}
