package jr.brian.faceship.deck

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import jr.brian.faceship.R
import jr.brian.faceship.home.HomeMessage
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.home.loadoutMissingText
import jr.brian.faceship.loadouts.Loadout
import jr.brian.faceship.loadouts.LoadoutEditor
import jr.brian.faceship.loadouts.LoadoutNotice
import jr.brian.faceship.loadouts.LoadoutsIntent
import jr.brian.faceship.loadouts.LoadoutsUiState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsIconButton
import jr.brian.faceship.ui.focus.focusEdgeRoom
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val KEY_PICKER = "loadout-picker"
private const val KEY_NEW = "loadout-new"
private const val KEY_NOTICE = "loadout-notice"
private const val KEY_MISSING = "loadout-missing"
private const val KEY_LOADOUT = "loadout-id-"
private const val EXPANDED_DEGREES = 180f

/**
 * The saved loadouts as rows above the deck's mod list: the picker (the matching loadout's name,
 * or Unsaved changes) with Save as new (in the [rail], Save and Import a mod as icons beside it),
 * and while open, each saved loadout to switch to, rename or
 * delete. Then any notice, and the mods a switch skipped. The name editor takes the whole panel
 * instead ([LoadoutNaming]). [pickerFocus] is where focus goes back to when it closes.
 */
fun LazyListScope.loadoutPicker(
    loadouts: LoadoutsUiState,
    mods: ModsUiState,
    onIntent: (LoadoutsIntent) -> Unit,
    onModsIntent: (ModsIntent) -> Unit,
    pickerFocus: FocusRequester? = null,
    rail: Boolean = false,
) {
    val enabled = mods.mods.filter { it.enabled }.map { it.name }
    val current = loadouts.current(enabled, mods.mods.map { it.name })
    val editor = loadouts.editor
    item(key = KEY_PICKER) {
        LoadoutPickerRow(
            current = current?.name,
            saved = loadouts.loadouts.isNotEmpty(),
            expanded = loadouts.expanded,
            onToggle = { onIntent(if (loadouts.loadouts.isEmpty()) LoadoutsIntent.StartNew else LoadoutsIntent.ToggleList) },
            onSaveNew = { onIntent(LoadoutsIntent.StartNew) },
            onImport = if (rail) {
                { onModsIntent(ModsIntent.PickArchive) }
            } else {
                null
            },
            importing = mods.importing,
            pickerModifier = pickerFocus?.let { Modifier.focusRequester(it) } ?: Modifier,
        )
    }
    loadouts.notice?.let { notice ->
        item(key = KEY_NOTICE) {
            LoadoutNoticeRow(text = noticeText(notice), onDismiss = { onIntent(LoadoutsIntent.DismissNotice) })
        }
    }
    (mods.message as? HomeMessage.LoadoutMissing)?.let { missing ->
        item(key = KEY_MISSING) {
            LoadoutNoticeRow(text = loadoutMissingText(missing.mods), onDismiss = { onModsIntent(ModsIntent.DismissMessage) })
        }
    }
    if (loadouts.expanded) {
        items(loadouts.loadouts, key = { KEY_LOADOUT + it.id }) { loadout ->
            when {
                editor is LoadoutEditor.ConfirmDelete && editor.id == loadout.id -> LoadoutDeleteRow(
                    name = loadout.name,
                    onDelete = { onIntent(LoadoutsIntent.Delete(loadout.id)) },
                    onCancel = { onIntent(LoadoutsIntent.CancelEdit) },
                )
                else -> LoadoutRow(
                    loadout = loadout,
                    current = loadout.id == current?.id,
                    onSwitch = { onIntent(LoadoutsIntent.Switch(loadout.id)) },
                    onRename = { onIntent(LoadoutsIntent.StartRename(loadout.id)) },
                    onDelete = { onIntent(LoadoutsIntent.StartDelete(loadout.id)) },
                )
            }
        }
    }
}

/**
 * The name editor for a new loadout or a rename, alone in the panel: the field on top, then any
 * notice (such as a name already taken), then the keyboard with Save. It scrolls only when a large
 * font makes it taller than the panel.
 */
@Composable
fun LoadoutNaming(
    loadouts: LoadoutsUiState,
    mods: ModsUiState,
    onIntent: (LoadoutsIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    val enabled = mods.mods.filter { it.enabled }.map { it.name }
    val notice = loadouts.notice?.let { noticeText(it) }
    val onCancel = { onIntent(LoadoutsIntent.CancelEdit) }
    val scrolling = modifier.verticalScroll(rememberScrollState()).padding(vertical = focusEdgeRoom())
    when (val editor = loadouts.editor) {
        LoadoutEditor.New -> LoadoutNameEditor(
            editorKey = KEY_NEW,
            initial = "",
            onConfirm = { onIntent(LoadoutsIntent.Create(it, enabled)) },
            onCancel = onCancel,
            notice = notice,
            modifier = scrolling,
        )
        is LoadoutEditor.Rename -> LoadoutNameEditor(
            editorKey = KEY_LOADOUT + editor.id,
            initial = editor.name,
            onConfirm = { onIntent(LoadoutsIntent.Rename(editor.id, it)) },
            onCancel = onCancel,
            notice = notice,
            modifier = scrolling,
        )
        is LoadoutEditor.ConfirmDelete, null -> Unit
    }
}

@Composable
private fun noticeText(notice: LoadoutNotice): String = when (notice) {
    is LoadoutNotice.NameTaken -> stringResource(R.string.loadout_name_taken, notice.name)
    LoadoutNotice.SaveFailed -> stringResource(R.string.loadout_save_failed)
}

/**
 * The current loadout's name (or Unsaved changes) with Save as new beside it, or under it in the
 * rail, where beside it the name would not fit.
 */
@Composable
private fun LoadoutPickerRow(
    current: String?,
    saved: Boolean,
    expanded: Boolean,
    onToggle: () -> Unit,
    onSaveNew: () -> Unit,
    modifier: Modifier = Modifier,
    onImport: (() -> Unit)? = null,
    importing: Boolean = false,
    pickerModifier: Modifier = Modifier,
) {
    if (onImport != null) {
        Row(
            modifier = modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LoadoutPicker(
                current = current,
                saved = saved,
                expanded = expanded,
                onToggle = onToggle,
                modifier = Modifier.weight(1f).then(pickerModifier),
            )
            FsIconButton(
                icon = painterResource(R.drawable.ic_save_loadout),
                contentDescription = stringResource(R.string.loadout_save_new_icon),
                onClick = onSaveNew,
            )
            FsIconButton(
                icon = painterResource(R.drawable.ic_import),
                contentDescription = stringResource(if (importing) R.string.mods_importing else R.string.mods_import),
                onClick = onImport,
                enabled = !importing,
            )
        }
        return
    }
    BoxWithConstraints(modifier = modifier.fillMaxWidth()) {
        val picker = @Composable { width: Modifier ->
            LoadoutPicker(
                current = current,
                saved = saved,
                expanded = expanded,
                onToggle = onToggle,
                modifier = width.then(pickerModifier),
            )
        }
        val saveNew = @Composable {
            FsButton(
                text = stringResource(R.string.loadout_save_new),
                onClick = onSaveNew,
                style = FsButtonStyle.Secondary,
            )
        }
        if (maxWidth < RailMinWidth) {
            Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                picker(Modifier.fillMaxWidth())
                saveNew()
            }
        } else {
            Row(
                horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                picker(Modifier.weight(1f))
                saveNew()
            }
        }
    }
}

/** The current loadout's name (or Unsaved changes); a tap opens the saved ones. */
@Composable
private fun LoadoutPicker(
    current: String?,
    saved: Boolean,
    expanded: Boolean,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = FsTheme.colors
    FsFocusRow(onClick = onToggle, modifier = modifier) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
            Text(
                text = stringResource(R.string.loadout_picker_label),
                style = FsTheme.typography.label,
                color = colors.textSecondary,
            )
            Text(
                text = when {
                    current != null -> current
                    saved -> stringResource(R.string.loadout_unsaved)
                    else -> stringResource(R.string.loadout_none_saved)
                },
                style = FsTheme.typography.title,
                color = if (current != null) colors.textPrimary else colors.warning.takeIf { saved } ?: colors.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (saved) {
            Icon(
                painter = painterResource(R.drawable.ic_expand),
                contentDescription = null,
                tint = colors.textSecondary,
                modifier = Modifier.rotate(if (expanded) EXPANDED_DEGREES else 0f),
            )
        }
    }
}

/** A saved loadout: a tap switches to it; rename and delete beside it. */
@Composable
private fun LoadoutRow(
    loadout: Loadout,
    current: Boolean,
    onSwitch: () -> Unit,
    onRename: () -> Unit,
    onDelete: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = FsTheme.colors
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FsFocusRow(
            onClick = onSwitch,
            selected = current,
            modifier = Modifier.weight(1f),
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
                Text(
                    text = loadout.name,
                    style = FsTheme.typography.body,
                    color = if (current) colors.accent else colors.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = modCount(loadout.mods.size),
                    style = FsTheme.typography.label,
                    color = colors.textSecondary,
                )
            }
            if (current) {
                Text(text = stringResource(R.string.loadout_current), style = FsTheme.typography.label, color = colors.accent)
            }
        }
        FsIconButton(
            icon = painterResource(R.drawable.ic_edit),
            contentDescription = stringResource(R.string.loadout_rename_action, loadout.name),
            onClick = onRename,
        )
        FsIconButton(
            icon = painterResource(R.drawable.ic_delete),
            contentDescription = stringResource(R.string.loadout_delete_action, loadout.name),
            onClick = onDelete,
        )
    }
}

@Composable
private fun modCount(count: Int): String =
    if (count == 0) stringResource(R.string.loadout_no_mods) else pluralStringResource(R.plurals.loadout_mod_count, count, count)

@Composable
private fun LoadoutDeleteRow(name: String, onDelete: () -> Unit, onCancel: () -> Unit, modifier: Modifier = Modifier) {
    LoadoutPromptRow(
        text = stringResource(R.string.loadout_confirm_delete, name),
        modifier = modifier,
    ) {
        FsButton(
            text = stringResource(R.string.loadout_cancel),
            onClick = onCancel,
            style = FsButtonStyle.Secondary,
        )
        FsButton(
            text = stringResource(R.string.loadout_delete),
            onClick = onDelete,
        )
    }
}

@Composable
private fun LoadoutNoticeRow(text: String, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    LoadoutPromptRow(text = text, modifier = modifier) {
        FsButton(
            text = stringResource(R.string.action_ok),
            onClick = onDismiss,
            style = FsButtonStyle.Secondary,
        )
    }
}

/** A line of text with its buttons at the end. */
@Composable
private fun LoadoutPromptRow(
    text: String,
    modifier: Modifier = Modifier,
    actions: @Composable () -> Unit,
) {
    Row(
        modifier = modifier.fillMaxWidth().padding(start = FsTheme.spacing.sm),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = text,
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
            modifier = Modifier.weight(1f),
        )
        actions()
    }
}

private const val PREVIEW_ID = "a"
private const val PREVIEW_ID_2 = "b"

@Composable
private fun PickerPreview(loadouts: LoadoutsUiState, modifier: Modifier = Modifier, rail: Boolean = false) {
    val first = stringResource(R.string.preview_mod_name)
    val mods = ModsUiState(
        loading = false,
        mods = listOf(
            ModItem(first, enabled = true, position = 1),
            ModItem(stringResource(R.string.preview_mod_name_2), enabled = false),
        ),
    )
    LazyColumn(
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
        modifier = modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
    ) {
        loadoutPicker(loadouts = loadouts, mods = mods, onIntent = {}, onModsIntent = {}, rail = rail)
    }
}

@FsPreviews
@Composable
private fun LoadoutPickerPreview() {
    FsTheme {
        val first = stringResource(R.string.preview_mod_name)
        PickerPreview(
            LoadoutsUiState(
                loading = false,
                loadouts = listOf(
                    Loadout(PREVIEW_ID, stringResource(R.string.preview_loadout_name), listOf(first)),
                    Loadout(PREVIEW_ID_2, stringResource(R.string.preview_loadout_name_2), emptyList()),
                ),
                activeId = PREVIEW_ID,
                expanded = true,
                editor = LoadoutEditor.ConfirmDelete(PREVIEW_ID_2, stringResource(R.string.preview_loadout_name_2)),
            ),
        )
    }
}

@FsPreviews
@Composable
private fun LoadoutPickerUnsavedPreview() {
    FsTheme {
        PickerPreview(
            LoadoutsUiState(
                loading = false,
                loadouts = listOf(Loadout(PREVIEW_ID, stringResource(R.string.preview_loadout_name), emptyList())),
                notice = LoadoutNotice.NameTaken(stringResource(R.string.preview_loadout_name)),
            ),
        )
    }
}

@FsPreviews
@Composable
private fun LoadoutPickerRailPreview() {
    FsTheme {
        PickerPreview(LoadoutsUiState(loading = false), modifier = Modifier.width(RailMinWidth))
    }
}

@FsPreviews
@Composable
private fun LoadoutPickerRailIconsPreview() {
    FsTheme {
        PickerPreview(LoadoutsUiState(loading = false), modifier = Modifier.width(RailMinWidth), rail = true)
    }
}

@FsPreviews
@Composable
private fun LoadoutNamingPreview() {
    FsTheme {
        LoadoutNaming(
            loadouts = LoadoutsUiState(
                loading = false,
                editor = LoadoutEditor.New,
                notice = LoadoutNotice.NameTaken(stringResource(R.string.preview_loadout_name)),
            ),
            mods = ModsUiState(loading = false),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}
