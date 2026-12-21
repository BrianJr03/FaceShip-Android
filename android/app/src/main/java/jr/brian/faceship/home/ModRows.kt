package jr.brian.faceship.home

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsIconButton
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.components.FsSwitchRow
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** A section title over the mod rows, with an optional hint line. */
@Composable
fun ModSectionHeader(
    title: String,
    modifier: Modifier = Modifier,
    hint: String? = null,
) {
    Column(
        modifier = modifier.padding(top = FsTheme.spacing.lg),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
    ) {
        Text(
            text = title,
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        if (hint != null) {
            Text(text = hint, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary)
        }
    }
}

/**
 * One mod: the whole row toggles it on A; while on, move arrows sit to its right (D-pad right to
 * reach them). The row follows itself into view when it moves under focus.
 */
@Composable
fun ModRow(
    mod: ModItem,
    onIntent: (ModsIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    FsCard(modifier = modifier.bringIntoViewOnFocus(key = mod.position to mod.enabled)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            FsSwitchRow(
                title = mod.name,
                description = mod.position?.let { stringResource(R.string.mods_load_order, it) },
                checked = mod.enabled,
                onCheckedChange = { onIntent(ModsIntent.Toggle(mod.name)) },
                modifier = Modifier.weight(1f),
            )
            if (mod.enabled) {
                Spacer(Modifier.width(FsTheme.spacing.md))
                MoveButtons(mod = mod, onIntent = onIntent)
            }
        }
    }
}

@Composable
private fun MoveButtons(mod: ModItem, onIntent: (ModsIntent) -> Unit, modifier: Modifier = Modifier) {
    Row(modifier = modifier, horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        FsIconButton(
            icon = painterResource(R.drawable.ic_move_up),
            contentDescription = stringResource(R.string.mods_move_up, mod.name),
            onClick = { onIntent(ModsIntent.MoveUp(mod.name)) },
            enabled = mod.canMoveUp,
        )
        FsIconButton(
            icon = painterResource(R.drawable.ic_move_down),
            contentDescription = stringResource(R.string.mods_move_down, mod.name),
            onClick = { onIntent(ModsIntent.MoveDown(mod.name)) },
            enabled = mod.canMoveDown,
        )
    }
}

/** Opens the system file picker for a mod zip; inert while one installs. */
@Composable
fun ImportRow(
    importing: Boolean,
    onImport: () -> Unit,
    modifier: Modifier = Modifier,
) {
    FsCard(modifier = modifier) {
        FsFocusRow(onClick = { if (!importing) onImport() }) {
            FsRowText(
                title = stringResource(if (importing) R.string.mods_importing else R.string.mods_import),
                description = stringResource(if (importing) R.string.mods_importing_hint else R.string.mods_import_hint),
            )
        }
    }
}

@FsPreviews
@Composable
private fun ModRowsPreview() {
    FsTheme {
        val first = stringResource(R.string.preview_mod_name)
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        ) {
            ModSectionHeader(
                title = stringResource(R.string.mods_on_title),
                hint = stringResource(R.string.mods_on_hint),
            )
            ModRow(ModItem(first, enabled = true, position = 1, canMoveDown = true), onIntent = {})
            ModRow(
                ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2, canMoveUp = true),
                onIntent = {},
            )
            ModSectionHeader(title = stringResource(R.string.mods_off_title))
            ModRow(ModItem(stringResource(R.string.preview_mod_name_3), enabled = false), onIntent = {})
            ImportRow(importing = false, onImport = {})
        }
    }
}
