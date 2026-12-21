package jr.brian.faceship.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import jr.brian.faceship.R
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Riivolution only, beside the categories: on, Discover hides mods whose files show no Riivolution mod. */
@Composable
fun RiivolutionOnlyChip(
    state: BrowseUiState,
    onIntent: (BrowseIntent) -> Unit,
    modifier: Modifier = Modifier,
    gamepad: Boolean = LocalDeckGamepad.current,
) {
    FilterChip(
        text = stringResource(R.string.discover_riivolution_only),
        selected = state.riivolutionOnly,
        onClick = { onIntent(BrowseIntent.ToggleRiivolutionOnly) },
        modifier = modifier,
        gamepad = gamepad,
        role = Role.Switch,
    )
}

/** On a card while Riivolution only is on and nothing is known of its files yet. */
@Composable
fun NotCheckedTag(modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Text(
        text = stringResource(R.string.discover_not_checked),
        style = FsTheme.typography.label,
        color = colors.textPrimary,
        modifier = modifier
            .clip(FsTheme.shapes.pill)
            .background(colors.surfaceHigh)
            .padding(horizontal = FsTheme.spacing.sm, vertical = FsTheme.spacing.xs),
    )
}

/**
 * Every mod of the whole list is hidden by Riivolution only: says so, with a button that turns the
 * filter off. With [takeFocus] (a hidden card still holds it) the button takes focus as it shows;
 * otherwise focus stays where it is, such as on the rail's chip.
 */
@Composable
fun NoRiivolutionState(onIntent: (BrowseIntent) -> Unit, takeFocus: Boolean, modifier: Modifier = Modifier) {
    val showAll = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (takeFocus) runCatching { showAll.requestFocus() } }
    EmptyState(
        title = stringResource(R.string.discover_no_riivolution_title),
        message = stringResource(R.string.discover_no_riivolution_message),
        modifier = modifier.fillMaxWidth(),
        action = {
            FsButton(
                text = stringResource(R.string.discover_show_every_mod),
                onClick = { onIntent(BrowseIntent.ToggleRiivolutionOnly) },
                modifier = Modifier.focusRequester(showAll),
            )
        },
    )
}

/**
 * The grid's cards: [BrowseUiState.shownMods], plus the card with focus ([focusedId]) while it is
 * hidden, so focus moves off it to a neighbor before it goes (see [neighborOf]).
 */
internal fun cardsOf(state: BrowseUiState, focusedId: Long?): List<GbMod> {
    val shown = state.shownMods
    if (focusedId == null || shown.any { it.id == focusedId }) return shown
    if (state.mods.none { it.id == focusedId }) return shown
    val keep = shown.mapTo(HashSet()) { it.id } + focusedId
    return state.mods.filter { it.id in keep }
}

/**
 * Where focus goes from [leaving], about to be hidden: the next card in [cards] that stays, else
 * the one before it; null when no other card shows.
 */
internal fun neighborOf(cards: List<Long>, leaving: Long, staying: Set<Long>): Long? {
    val at = cards.indexOf(leaving)
    if (at < 0) return null
    return cards.drop(at + 1).firstOrNull { it in staying } ?: cards.take(at).lastOrNull { it in staying }
}

@FsPreviews
@Composable
private fun RiivolutionFilterPreview() {
    FsTheme {
        val author = stringResource(R.string.preview_gb_author)
        val category = stringResource(R.string.preview_gb_category)
        val mod = previewMod(1, stringResource(R.string.preview_mod_name), author, category)
        val state = BrowseUiState(
            mods = listOf(mod),
            status = BrowseStatus.Ready,
            riivolutionOnly = true,
            riivolution = mapOf(2L to GbFileContents.NotRiivolution),
        )
        Column(
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            CategoryChips(
                categories = emptyList(),
                selectedId = null,
                onPick = {},
                gamepad = true,
                leading = { RiivolutionOnlyChip(state = state, onIntent = {}, gamepad = true) },
            )
            GbModCard(
                mod = mod,
                onOpen = {},
                modifier = Modifier.width(FsTheme.spacing.xxxl * CARD_WIDTH_STEPS),
                notChecked = state.notChecked(mod.id),
            )
        }
    }
}

@FsPreviews
@Composable
private fun NoRiivolutionStatePreview() {
    FsTheme {
        NoRiivolutionState(onIntent = {}, takeFocus = false, modifier = Modifier.background(FsTheme.colors.background))
    }
}
