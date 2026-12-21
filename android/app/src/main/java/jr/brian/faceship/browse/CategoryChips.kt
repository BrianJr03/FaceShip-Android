package jr.brian.faceship.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.mods.GbCategory
import jr.brian.faceship.mods.GbSort
import jr.brian.faceship.ui.components.FsFill
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.focusEdgeRoom
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * GameBanana's categories as one scrolling row: picking one narrows the list to it, picking it
 * again shows every category. With [gamepad] the chips take D-pad focus (the top screen, the rail:
 * the default under [LocalDeckGamepad]); without, touch only (the bottom screen's deck). [leading]
 * chips go first in the same row.
 */
@Composable
fun CategoryChips(
    categories: List<GbCategory>,
    selectedId: Long?,
    onPick: (Long) -> Unit,
    modifier: Modifier = Modifier,
    gamepad: Boolean = LocalDeckGamepad.current,
    leading: @Composable RowScope.() -> Unit = {},
) {
    // Room for the focus ring, which draws outside each chip and would be clipped by the scroll.
    val ringRoom = FsTheme.focus.ringGap + FsTheme.focus.ringWidth
    val label = stringResource(R.string.discover_categories)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .semantics { contentDescription = label }
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = focusEdgeRoom(), vertical = ringRoom),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        leading()
        categories.forEach { category ->
            FilterChip(
                text = category.name,
                selected = category.id == selectedId,
                onClick = { onPick(category.id) },
                gamepad = gamepad,
            )
        }
    }
}

/** Most downloaded or New: the whole list in that order (neither while searching). [modifier] goes on each chip. */
@Composable
internal fun SortChipItems(
    state: BrowseUiState,
    onIntent: (BrowseIntent) -> Unit,
    modifier: Modifier = Modifier,
    gamepad: Boolean = LocalDeckGamepad.current,
) {
    GbSort.entries.forEach { sort ->
        FilterChip(
            text = stringResource(sort.labelRes()),
            selected = state.searchedQuery.isEmpty() && state.sort == sort,
            onClick = { onIntent(BrowseIntent.ShowAll(sort)) },
            modifier = modifier,
            gamepad = gamepad,
        )
    }
}

private fun GbSort.labelRes(): Int = when (this) {
    GbSort.MostDownloaded -> R.string.discover_chip_most_downloaded
    GbSort.Newest -> R.string.discover_chip_newest
}

/**
 * A pill that shows whether it is [selected]; with [gamepad] it also takes D-pad focus. [role] is
 * a radio button in a group of choices, or a switch on its own.
 */
@Composable
internal fun FilterChip(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    gamepad: Boolean = LocalDeckGamepad.current,
    role: Role = Role.RadioButton,
) {
    val colors = FsTheme.colors
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val fill = when {
        selected -> FsFill(top = colors.glassHigh, border = colors.accent)
        focused -> FsFill(top = colors.glassHigh, border = colors.glassBorder)
        else -> FsFill(top = Color.Transparent, border = colors.glassBorder)
    }
    val focus = if (gamepad) {
        Modifier
            .fsFocusIndication(source, FsTheme.shapes.pill, FsTheme.focus.scaleControl)
            .focusControl(onActivate = onClick, interactionSource = source)
    } else {
        Modifier
    }
    Box(
        modifier = modifier
            .heightIn(min = FsTheme.focus.minTarget)
            .then(focus)
            .fsFill(fill, FsTheme.shapes.pill)
            // focusControl owns gamepad focus; the selectable is for touch only.
            .focusProperties { canFocus = false }
            .selectable(
                selected = selected,
                interactionSource = source,
                indication = ripple(),
                role = role,
                onClick = onClick,
            )
            .padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.sm),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = FsTheme.typography.label,
            color = if (selected) colors.accent else colors.textSecondary,
        )
    }
}

@FsPreviews
@Composable
private fun CategoryChipsPreview() {
    FsTheme {
        val categories = listOf(
            GbCategory(1, stringResource(R.string.preview_gb_category_files), 25),
            GbCategory(2, stringResource(R.string.preview_gb_category_maps), 18),
            GbCategory(3, stringResource(R.string.preview_gb_category_skins), 6),
        )
        Column(
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            CategoryChips(categories = categories, selectedId = null, onPick = {})
            CategoryChips(categories = categories, selectedId = 2, onPick = {}, gamepad = true)
        }
    }
}
