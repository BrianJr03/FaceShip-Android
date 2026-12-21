package jr.brian.faceship.browse

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.components.glassFill
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.focus.deckControl
import jr.brian.faceship.ui.focus.focusEdgeRoom
import jr.brian.faceship.ui.focus.isBackKey
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The deck's Discover tab wired to the same [browse] and [details] as the top screen. Whether its
 * keyboard is open ([typing]) lives in the deck's state, so the deck can make room for it.
 */
@Composable
fun DiscoverDeckRoute(
    browse: BrowseViewModel,
    details: ModDetailsViewModel,
    onModsIntent: (ModsIntent) -> Unit,
    typing: Boolean,
    onTypingChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    rail: Boolean = false,
    setupNeeded: Boolean = false,
) {
    val browseState by browse.state.collectAsStateWithLifecycle()
    val detailsState by details.state.collectAsStateWithLifecycle()
    val shownIds = remember(browseState.shownMods) { browseState.shownMods.mapTo(HashSet()) { it.id } }
    LaunchedEffect(shownIds) { details.onIntent(ModDetailsIntent.Shown(shownIds)) }
    DiscoverDeck(
        browse = browseState,
        details = detailsState,
        onBrowseIntent = browse::onIntent,
        onDetailsIntent = details::onIntent,
        onReady = { answerReady(it, detailsState, details::onIntent, onModsIntent) },
        typing = typing,
        onTypingChange = onTypingChange,
        modifier = modifier,
        rail = rail,
        setupNeeded = setupNeeded,
    )
}

/**
 * The search box (while [typing], its keyboard takes the rest of the panel), the list's order and
 * categories at their full height, then Install for the mod in focus on the showcase, with its
 * progress and the Turn on offer, in the space left (it scrolls when that is short), so it never
 * goes under the deck's Import and Play row. Touch only on the bottom screen. In the single
 * screen's [rail] (no Import and Play row) the gamepad reaches it too, B closes the keyboard, and
 * the whole panel scrolls instead, with the card's name and file in full, so all of it can be read.
 */
@Composable
fun DiscoverDeck(
    browse: BrowseUiState,
    details: ModDetailsUiState,
    onBrowseIntent: (BrowseIntent) -> Unit,
    onDetailsIntent: (ModDetailsIntent) -> Unit,
    onReady: (ReadyAnswer) -> Unit,
    modifier: Modifier = Modifier,
    typing: Boolean = false,
    onTypingChange: (Boolean) -> Unit = {},
    rail: Boolean = false,
    setupNeeded: Boolean = false,
) {
    val searchBox = remember { FocusRequester() }
    val panelScroll = rememberScrollState()
    val cardScroll = rememberScrollState()
    val gamepad = LocalDeckGamepad.current
    // In the rail, focus goes back to the box when the keyboard closes under it.
    val closeKeyboard = {
        onTypingChange(false)
        if (gamepad) runCatching { searchBox.requestFocus() }
    }
    Column(
        modifier = modifier
            .onKeyEvent { event ->
                if (!typing || !event.isBackKey()) return@onKeyEvent false
                if (event.type == KeyEventType.KeyDown) closeKeyboard()
                true
            }
            .then(if (rail && !typing) Modifier.railScroll(panelScroll) else Modifier),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        DeckSearchBox(
            query = browse.query,
            typing = typing,
            onClick = { onTypingChange(!typing) },
            modifier = Modifier.focusRequester(searchBox),
        )
        if (typing) {
            DeckKeyboard(
                modifier = Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                onType = { onBrowseIntent(BrowseIntent.QueryChanged(browse.query + it)) },
                onDelete = { onBrowseIntent(BrowseIntent.QueryChanged(browse.query.dropLast(1))) },
                onClear = { onBrowseIntent(BrowseIntent.ClearSearch) },
                onSearch = {
                    onBrowseIntent(BrowseIntent.Search)
                    closeKeyboard()
                },
            )
        } else {
            DeckFilters(browse = browse, onIntent = onBrowseIntent)
            DeckInstallCard(
                state = details,
                onIntent = onDetailsIntent,
                onReady = onReady,
                rail = rail,
                setupNeeded = setupNeeded,
                modifier = if (rail) Modifier else Modifier.weight(1f, fill = false).verticalScroll(cardScroll),
            )
        }
    }
}

/** Room above and below for the first and last controls' focus rings, which the scroll clips. */
@Composable
private fun Modifier.railScroll(state: ScrollState): Modifier =
    verticalScroll(state).padding(vertical = focusEdgeRoom())

@Composable
private fun DeckFilters(browse: BrowseUiState, onIntent: (BrowseIntent) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        SortChips(state = browse, onIntent = onIntent)
        CategoryChips(
            categories = if (browse.showCategories) browse.categories else emptyList(),
            selectedId = browse.categoryId,
            onPick = { onIntent(BrowseIntent.PickCategory(it)) },
            leading = { RiivolutionOnlyChip(state = browse, onIntent = onIntent) },
        )
    }
}

@Composable
private fun DeckSearchBox(query: String, typing: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Box(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.focus.minTarget)
            .deckControl(
                onClick = onClick,
                shape = FsTheme.shapes.pill,
                role = Role.Button,
                onClickLabel = stringResource(
                    if (typing) R.string.discover_keyboard_close else R.string.discover_keyboard_open,
                ),
            )
            .fsFill(glassFill(focused = typing), FsTheme.shapes.pill)
            .padding(horizontal = FsTheme.spacing.lg, vertical = FsTheme.spacing.sm),
        contentAlignment = Alignment.CenterStart,
    ) {
        Text(
            text = query.ifEmpty { stringResource(R.string.browse_search_hint) },
            style = FsTheme.typography.body,
            color = if (query.isEmpty()) colors.textTertiary else colors.textPrimary,
        )
    }
}

@Composable
private fun SortChips(state: BrowseUiState, onIntent: (BrowseIntent) -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier.fillMaxWidth().selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        SortChipItems(state = state, onIntent = onIntent, modifier = Modifier.weight(1f))
    }
}
