package jr.brian.faceship.cheats

import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsSwitch
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Narrower than this (the rail, the bottom deck), Remove goes under the code instead of beside it. */
private val CheatRowStackBelow = 560.dp

/**
 * One code: the row flips it on A or a tap, with its notes and, for a code the game can't run,
 * why (the row stays focusable so the reason can be read, but does nothing). Remove beside or
 * under it asks for a second press; [onRemove] is told whether it held gamepad focus.
 */
@Composable
fun CheatRow(
    code: CheatCode,
    confirmingRemove: Boolean,
    onToggle: () -> Unit,
    onRemove: (focused: Boolean) -> Unit,
    modifier: Modifier = Modifier,
    focusRequester: FocusRequester? = null,
) {
    val removeSource = remember { MutableInteractionSource() }
    val removeFocused by removeSource.collectIsFocusedAsState()
    BoxWithConstraints(modifier = modifier.fillMaxWidth()) {
        val toggle = @Composable { rowModifier: Modifier ->
            CheatToggle(code = code, onToggle = onToggle, focusRequester = focusRequester, modifier = rowModifier)
        }
        val remove = @Composable {
            FsButton(
                text = stringResource(if (confirmingRemove) R.string.cheats_confirm_remove else R.string.cheats_remove),
                onClick = { onRemove(removeFocused) },
                style = FsButtonStyle.Secondary,
                interactionSource = removeSource,
            )
        }
        if (maxWidth < CheatRowStackBelow) {
            Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
                toggle(Modifier)
                Row(modifier = Modifier.padding(horizontal = FsTheme.spacing.md)) { remove() }
            }
        } else {
            Row(
                horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                toggle(Modifier.weight(1f))
                remove()
            }
        }
    }
}

@Composable
private fun CheatToggle(code: CheatCode, onToggle: () -> Unit, focusRequester: FocusRequester?, modifier: Modifier = Modifier) {
    FsFocusRow(
        onClick = onToggle,
        enabled = code.supported,
        role = Role.Switch,
        modifier = modifier
            .then(if (focusRequester != null) Modifier.focusRequester(focusRequester) else Modifier)
            .semantics { toggleableState = ToggleableState(code.enabled) },
    ) {
        CheatText(code = code, modifier = Modifier.weight(1f))
        Spacer(Modifier.width(FsTheme.spacing.lg))
        FsSwitch(checked = code.enabled, enabled = code.supported)
    }
}

@Composable
private fun CheatText(code: CheatCode, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(
            text = code.name,
            style = FsTheme.typography.body,
            color = if (code.supported) colors.textPrimary else colors.textTertiary,
        )
        if (code.gct) {
            Text(text = stringResource(R.string.cheats_gct_note), style = FsTheme.typography.label, color = colors.textSecondary)
        }
        code.notes.filter { it.isNotBlank() }.forEach { note ->
            Text(text = note, style = FsTheme.typography.label, color = colors.textSecondary)
        }
        code.unsupported?.let { reason ->
            Text(text = unsupportedText(reason), style = FsTheme.typography.label, color = colors.warning)
        }
    }
}

@Composable
private fun unsupportedText(reason: CheatUnsupported): String = when (reason) {
    is CheatUnsupported.CodeType -> stringResource(R.string.cheats_unsupported_type, reason.type)
    CheatUnsupported.Fill -> stringResource(R.string.cheats_unsupported_fill)
    CheatUnsupported.Truncated -> stringResource(R.string.cheats_unsupported_truncated)
    CheatUnsupported.Program -> stringResource(R.string.cheats_unsupported_program)
    is CheatUnsupported.Other -> stringResource(R.string.cheats_unsupported_other)
}

@Composable
internal fun previewCheats(): List<CheatCode> = listOf(
    CheatCode(
        name = stringResource(R.string.preview_cheat_name),
        lines = listOf(PREVIEW_LINE),
        notes = listOf(stringResource(R.string.preview_cheat_note)),
        enabled = true,
    ),
    CheatCode(name = stringResource(R.string.preview_cheat_name_2), lines = listOf(PREVIEW_LINE)),
    CheatCode(
        name = stringResource(R.string.preview_cheat_name_3),
        lines = listOf(PREVIEW_LINE),
        unsupported = CheatUnsupported.CodeType(PREVIEW_CODE_TYPE),
    ),
    CheatCode(name = stringResource(R.string.preview_cheat_name_4), lines = listOf(PREVIEW_LINE), unsupported = CheatUnsupported.Fill),
    CheatCode(name = stringResource(R.string.preview_cheat_name_5), lines = listOf(PREVIEW_LINE), unsupported = CheatUnsupported.Program),
    CheatCode(name = stringResource(R.string.preview_cheat_name_gct), lines = listOf(PREVIEW_LINE, PREVIEW_LINE), gct = true),
)

private const val PREVIEW_LINE = "04001000 00000063"
private const val PREVIEW_CODE_TYPE = "C2"

@FsPreviews
@Composable
private fun CheatRowPreview() {
    FsTheme {
        val codes = previewCheats()
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        ) {
            FsCard {
                codes.forEachIndexed { index, code ->
                    CheatRow(code = code, confirmingRemove = index == 1, onToggle = {}, onRemove = {})
                }
            }
        }
    }
}
