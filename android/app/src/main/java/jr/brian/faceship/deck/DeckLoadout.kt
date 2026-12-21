package jr.brian.faceship.deck

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.zIndex
import jr.brian.faceship.R
import jr.brian.faceship.dual.TouchActionButton
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModSectionHeader
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.loadouts.LoadoutsIntent
import jr.brian.faceship.loadouts.LoadoutsUiState
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsSwitch
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.focus.deckControl
import jr.brian.faceship.ui.focus.focusEdgeRoom
import jr.brian.faceship.ui.theme.FsDeckPreviews
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsRailPreviews
import jr.brian.faceship.ui.theme.FsTheme
import jr.brian.faceship.ui.theme.toneContainer

private const val KEY_NO_GAME = "no-game"
private const val KEY_EMPTY = "empty"
private const val KEY_ON_HINT = "on-hint"
private const val KEY_OFF_HEADER = "off-header"
private const val KEY_IMPORT = "import"
private const val NAME_LINES = 2
private const val ROW_ART_RATIO = 1f

/**
 * The deck's Loadout: the mods that are on in load order with drag handles, then the
 * off ones. The selected row (the mod focused on the top screen, or the row last tapped) also
 * lists its Riivolution files. A tap on a row selects it without moving gamepad focus; the
 * switch turns it on or off; dragging a handle reorders, saved when let go. After a crash,
 * [suggestedOff] shows struck through with a Suggested off tag: a preview only, its switch and
 * the saved list stay as they are until the player turns it off. The saved [loadouts] picker
 * sits above the list; while a loadout name is typed, its editor takes the whole card. With
 * [importRow] (the single screen's rail, which has no Import button below), Import a mod is the
 * list's last row.
 */
@Composable
fun DeckLoadout(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    modifier: Modifier = Modifier,
    suggestedOff: String? = null,
    loadouts: LoadoutsUiState = LoadoutsUiState(),
    onLoadoutsIntent: (LoadoutsIntent) -> Unit = {},
    importRow: Boolean = false,
) {
    val (on, off) = remember(state.mods) { state.mods.partition { it.enabled } }
    var drag by remember { mutableStateOf<DeckDrag?>(null) }
    var step by remember { mutableFloatStateOf(0f) }
    val gap = with(LocalDensity.current) { FsTheme.spacing.xs.toPx() }
    val shownOn = drag?.preview(on, step) ?: on
    val selected = state.showcased?.name
    val currentOn by rememberUpdatedState(on)
    val pickerFocus = remember { FocusRequester() }
    NamingFocusReturn(naming = loadouts.naming, target = pickerFocus)
    FsCard(modifier = modifier) {
        if (!state.loading && loadouts.naming) {
            LoadoutNaming(loadouts = loadouts, mods = state, onIntent = onLoadoutsIntent, modifier = Modifier.fillMaxWidth())
            return@FsCard
        }
        LazyColumn(
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
            contentPadding = PaddingValues(vertical = focusEdgeRoom()),
            modifier = Modifier.fillMaxWidth(),
        ) {
            if (!state.loading && !state.gameFilesPresent) {
                item(key = KEY_NO_GAME) { DeckSetupNote(path = state.setup.gameFiles.path) }
            }
            if (!state.loading && !loadouts.loading) {
                loadoutPicker(
                    loadouts = loadouts,
                    mods = state,
                    onIntent = onLoadoutsIntent,
                    onModsIntent = onIntent,
                    pickerFocus = pickerFocus,
                )
            }
            if (!state.loading && state.mods.isEmpty()) {
                item(key = KEY_EMPTY) { DeckNote(stringResource(R.string.bottom_summary_none_installed)) }
            }
            if (on.isNotEmpty()) {
                item(key = KEY_ON_HINT) { DeckNote(stringResource(R.string.mods_on_hint)) }
            }
            items(shownOn, key = { it.name }) { mod ->
                val dragging = drag?.name == mod.name
                DeckModRow(
                    mod = mod,
                    position = shownOn.indexOf(mod) + 1,
                    selected = mod.name == selected,
                    onIntent = onIntent,
                    suggestedOff = mod.name == suggestedOff,
                    handle = Modifier.pointerInput(mod.name) {
                        detectVerticalDragGestures(
                            onDragStart = {
                                val from = currentOn.indexOfFirst { it.name == mod.name }
                                if (from >= 0) {
                                    drag = DeckDrag(mod.name, from)
                                    onIntent(ModsIntent.SelectMod(mod.name))
                                }
                            },
                            onVerticalDrag = { change, by ->
                                change.consume()
                                drag = drag?.let { it.copy(offset = it.offset + by) }
                            },
                            onDragEnd = {
                                drag?.let { d ->
                                    val to = d.target(step, currentOn.size)
                                    if (to != d.from) onIntent(ModsIntent.MoveTo(d.name, to))
                                }
                                drag = null
                            },
                            onDragCancel = { drag = null },
                        )
                    },
                    modifier = Modifier
                        .then(if (dragging) Modifier.zIndex(1f) else Modifier)
                        .graphicsLayer { translationY = drag?.takeIf { dragging }?.slack(step, on.size) ?: 0f }
                        .onSizeChanged { if (it.height > 0) step = it.height + gap },
                )
            }
            if (off.isNotEmpty()) {
                item(key = KEY_OFF_HEADER) { ModSectionHeader(title = stringResource(R.string.mods_off_title)) }
            }
            items(off, key = { it.name }) { mod ->
                DeckModRow(mod = mod, position = null, selected = mod.name == selected, onIntent = onIntent)
            }
            if (importRow) {
                item(key = KEY_IMPORT) {
                    DeckImportRow(importing = state.importing, onIntent = onIntent, modifier = Modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun DeckImportRow(importing: Boolean, onIntent: (ModsIntent) -> Unit, modifier: Modifier = Modifier) {
    TouchActionButton(
        text = stringResource(if (importing) R.string.mods_importing else R.string.mods_import),
        onClick = { onIntent(ModsIntent.PickArchive) },
        enabled = !importing,
        compact = true,
        modifier = modifier.padding(top = FsTheme.spacing.sm),
    )
}

/** In the rail, focus goes back to the picker once the name editor closes (its field is gone). */
@Composable
private fun NamingFocusReturn(naming: Boolean, target: FocusRequester) {
    val gamepad = LocalDeckGamepad.current
    var wasNaming by remember { mutableStateOf(false) }
    LaunchedEffect(naming) {
        when {
            naming -> wasNaming = true
            wasNaming -> {
                wasNaming = false
                if (gamepad) {
                    // The list comes back in place of the editor at the next layout.
                    withFrameNanos { }
                    runCatching { target.requestFocus() }
                }
            }
        }
    }
}

@Composable
private fun DeckNote(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = modifier.padding(FsTheme.spacing.sm),
    )
}

/**
 * Handle and place (while on), cover, name and switch; an off row starts with its cover. Touch only on the bottom screen; in the rail the row
 * takes gamepad focus (which selects its mod) and A turns it on or off.
 */
@Composable
private fun DeckModRow(
    mod: ModItem,
    position: Int?,
    selected: Boolean,
    onIntent: (ModsIntent) -> Unit,
    modifier: Modifier = Modifier,
    suggestedOff: Boolean = false,
    handle: Modifier = Modifier,
) {
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.medium
    val minTarget = FsTheme.focus.minTarget
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = minTarget)
            .onFocusChanged { if (it.isFocused) onIntent(ModsIntent.SelectMod(mod.name)) }
            .deckControl(
                onClick = { onIntent(ModsIntent.SelectMod(mod.name)) },
                shape = shape,
                role = Role.Button,
                onClickLabel = stringResource(R.string.loadout_select_row, mod.name),
                onActivate = { onIntent(ModsIntent.Toggle(mod.name)) },
            )
            .clip(shape)
            .background(if (selected) colors.glassHigh else Color.Transparent)
            .semantics { this.selected = selected }
            .then(if (position == null) Modifier.padding(start = FsTheme.spacing.sm) else Modifier),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        if (position != null) {
            DragHandle(position = position, name = mod.name, selected = selected, handle = handle)
        }
        ModArt(
            name = mod.name,
            thumbnailUrl = mod.thumbnailUrl,
            small = true,
            ratio = ROW_ART_RATIO,
            modifier = Modifier.size(FsTheme.sky.rowArt),
        )
        DeckModName(
            name = mod.name,
            suggestedOff = suggestedOff,
            files = if (selected) mod.xmls else null,
            modifier = Modifier.weight(1f),
        )
        val toggleDescription = stringResource(R.string.loadout_toggle, mod.name)
        Box(
            modifier = Modifier
                .heightIn(min = minTarget)
                .focusProperties { canFocus = false }
                .toggleable(
                    value = mod.enabled,
                    interactionSource = null,
                    indication = ripple(),
                    role = Role.Switch,
                    onValueChange = { onIntent(ModsIntent.Toggle(mod.name)) },
                )
                .semantics { contentDescription = toggleDescription }
                .padding(horizontal = FsTheme.spacing.sm),
            contentAlignment = Alignment.Center,
        ) {
            FsSwitch(checked = mod.enabled)
        }
    }
}

/** The drag handle and the mod's place in the load order, for a row that is on. */
@Composable
private fun DragHandle(position: Int, name: String, selected: Boolean, handle: Modifier) {
    val colors = FsTheme.colors
    val handleDescription = stringResource(R.string.loadout_drag_handle, name)
    Box(
        modifier = handle
            .size(FsTheme.focus.minTarget)
            .semantics { contentDescription = handleDescription },
        contentAlignment = Alignment.Center,
    ) {
        Icon(painter = painterResource(R.drawable.ic_drag_handle), contentDescription = null, tint = colors.textSecondary)
    }
    Text(
        text = stringResource(R.string.loadout_tile_position, position),
        style = FsTheme.typography.title,
        color = if (selected) colors.accent else colors.textSecondary,
    )
}

/**
 * The name, struck through and dimmed over a Suggested off tag while [suggestedOff]; with [files]
 * (the selected row) its Riivolution files in a line under it.
 */
@Composable
private fun DeckModName(name: String, suggestedOff: Boolean, files: List<String>?, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(
            text = name,
            style = FsTheme.typography.body,
            color = if (suggestedOff) colors.textTertiary else colors.textPrimary,
            textDecoration = if (suggestedOff) TextDecoration.LineThrough else null,
            maxLines = NAME_LINES,
            overflow = TextOverflow.Ellipsis,
        )
        if (files != null) {
            Text(
                text = modFilesText(files),
                style = FsTheme.typography.label,
                color = if (files.isEmpty()) colors.textTertiary else colors.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (suggestedOff) SuggestedOffTag()
    }
}

@Composable
private fun SuggestedOffTag(modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Text(
        text = stringResource(R.string.safe_mode_suggested_off),
        style = FsTheme.typography.label,
        color = colors.warning,
        modifier = modifier
            .clip(FsTheme.shapes.pill)
            .background(colors.toneContainer(colors.warning))
            .padding(horizontal = FsTheme.spacing.sm, vertical = FsTheme.spacing.xs),
    )
}

@FsPreviews
@Composable
private fun DeckLoadoutPreview() {
    FsTheme {
        val first = stringResource(R.string.preview_mod_name)
        DeckLoadout(
            state = ModsUiState(
                loading = false,
                mods = listOf(
                    ModItem(first, enabled = true, position = 1),
                    ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2),
                    ModItem(stringResource(R.string.preview_mod_name_3), enabled = false),
                ),
                selectedMod = first,
            ),
            onIntent = {},
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DeckLoadoutSuggestedOffPreview() {
    FsTheme {
        val second = stringResource(R.string.preview_mod_name_2)
        DeckLoadout(
            state = ModsUiState(
                loading = false,
                mods = listOf(
                    ModItem(stringResource(R.string.preview_mod_name), enabled = true, position = 1),
                    ModItem(second, enabled = true, position = 2),
                ),
            ),
            onIntent = {},
            suggestedOff = second,
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}

@Composable
private fun PreviewLoadoutOnScreen(
    modifier: Modifier = Modifier,
    suggestedOff: String? = null,
    importRow: Boolean = false,
) {
    val first = stringResource(R.string.preview_mod_name)
    val state = ModsUiState(
        loading = false,
        mods = listOf(
            ModItem(first, enabled = true, position = 1, xmls = listOf(stringResource(R.string.preview_mod_xml))),
            ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2),
            ModItem(stringResource(R.string.preview_mod_name_3), enabled = false),
        ),
        selectedMod = first,
    )
    DeckLoadout(
        state = state,
        onIntent = {},
        suggestedOff = suggestedOff,
        importRow = importRow,
        modifier = modifier
            .background(FsTheme.colors.background)
            .padding(FsTheme.spacing.lg),
    )
}

@FsRailPreviews
@Composable
private fun DeckLoadoutRailPreview() {
    FsTheme { PreviewLoadoutOnScreen(suggestedOff = stringResource(R.string.preview_mod_name_2), importRow = true) }
}

@FsDeckPreviews
@Composable
private fun DeckLoadoutDeckPreview() {
    FsTheme { PreviewLoadoutOnScreen(suggestedOff = stringResource(R.string.preview_mod_name_2)) }
}
