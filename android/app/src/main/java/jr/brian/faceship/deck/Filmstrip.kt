package jr.brian.faceship.deck

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.ui.components.FsFill
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.components.glassFill
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val TILE_WIDTH_PLANETS = 2
private const val TILE_NAME_LINES = 2

/**
 * Your mods as a row of tiles, on ones first in load order, then the off ones. Focusing a tile
 * shows it in the showcase; A toggles it and a tap on the top screen selects it. Focus
 * entering the row lands on the [selected] tile, and when the selection changes elsewhere (a tap
 * on the deck, a carried mod moving) the row scrolls to it, and focus follows it only if it was
 * already on a tile, so a deck tap never pulls focus off Play.
 */
@Composable
fun Filmstrip(
    mods: List<ModItem>,
    selected: String?,
    carrying: String?,
    onIntent: (ModsIntent) -> Unit,
    modifier: Modifier = Modifier,
    listState: LazyListState = rememberLazyListState(),
) {
    val requesters = remember { mutableMapOf<String, FocusRequester>() }
    var focusedTile by remember { mutableStateOf<String?>(null) }
    val index = mods.indexOfFirst { it.name == selected }
    val reducedMotion = FsTheme.motion.reduced
    LaunchedEffect(selected, index) {
        if (index < 0) return@LaunchedEffect
        if (!listState.fullyShows(index)) {
            if (reducedMotion) listState.scrollToItem(index) else listState.animateScrollToItem(index)
        }
        if (focusedTile != null && focusedTile != selected) {
            withFrameNanos { }
            runCatching { requesters[selected]?.requestFocus() }
        }
    }
    val ring = FsTheme.focus.ringGap + FsTheme.focus.ringWidth + FsTheme.spacing.sm
    LazyRow(
        state = listState,
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        contentPadding = PaddingValues(horizontal = ring, vertical = ring),
        modifier = modifier
            .fillMaxWidth()
            .focusProperties {
                onEnter = {
                    val target = selected?.let { requesters[it] }
                    if (target != null) runCatching { target.requestFocus() }
                }
            }
            .focusGroup(),
    ) {
        items(mods, key = { it.name }) { mod ->
            FilmstripTile(
                mod = mod,
                selected = mod.name == selected,
                carried = mod.name == carrying,
                onActivate = { onIntent(ModsIntent.Toggle(mod.name)) },
                onClick = { onIntent(ModsIntent.SelectMod(mod.name)) },
                modifier = Modifier
                    .focusRequester(requesters.getOrPut(mod.name) { FocusRequester() })
                    .onFocusChanged { state ->
                        if (state.isFocused) {
                            focusedTile = mod.name
                            onIntent(ModsIntent.SelectMod(mod.name))
                        } else if (focusedTile == mod.name) {
                            focusedTile = null
                        }
                    },
            )
        }
    }
}

private fun LazyListState.fullyShows(index: Int): Boolean {
    val item = layoutInfo.visibleItemsInfo.firstOrNull { it.index == index } ?: return false
    return item.offset >= layoutInfo.viewportStartOffset &&
        item.offset + item.size <= layoutInfo.viewportEndOffset
}

/**
 * One mod: small art, its name and its place in the load order (or Off). The [selected] tile wears
 * the accent border even while focus is elsewhere; the [carried] one lifts.
 */
@Composable
fun FilmstripTile(
    mod: ModItem,
    selected: Boolean,
    carried: Boolean,
    onActivate: () -> Unit,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.medium
    val fill = when {
        carried -> FsFill(top = colors.glassHigh, border = colors.accent)
        selected -> FsFill(top = if (focused) colors.glassHigh else colors.glass, border = colors.accent)
        else -> glassFill(focused)
    }
    Column(
        modifier = modifier
            .width(FsTheme.sky.planetSmall * TILE_WIDTH_PLANETS)
            .then(if (carried) Modifier.offset(y = -FsTheme.spacing.sm) else Modifier)
            .fsFocusIndication(source, shape, FsTheme.focus.scaleControl)
            .fsFill(fill, shape)
            .focusControl(onActivate = onActivate, interactionSource = source)
            .focusProperties { canFocus = false }
            .clickable(interactionSource = source, indication = ripple(), role = Role.Button, onClick = onClick)
            .semantics { this.selected = selected }
            .padding(FsTheme.spacing.sm),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
    ) {
        ModArt(name = mod.name, thumbnailUrl = mod.thumbnailUrl, small = true, modifier = Modifier.fillMaxWidth())
        Text(
            text = mod.name,
            style = FsTheme.typography.body,
            color = colors.textPrimary,
            maxLines = TILE_NAME_LINES,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = mod.position?.let { stringResource(R.string.mods_load_order, it) } ?: stringResource(R.string.loadout_off),
            style = FsTheme.typography.label,
            color = if (mod.enabled) colors.success else colors.textSecondary,
        )
    }
}

@FsPreviews
@Composable
private fun FilmstripPreview() {
    FsTheme {
        val first = stringResource(R.string.preview_mod_name)
        Filmstrip(
            mods = listOf(
                ModItem(first, enabled = true, position = 1),
                ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2),
                ModItem(stringResource(R.string.preview_mod_name_3), enabled = false),
            ),
            selected = first,
            carrying = null,
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
        )
    }
}
