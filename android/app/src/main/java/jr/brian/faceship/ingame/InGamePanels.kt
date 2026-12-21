package jr.brian.faceship.ingame

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFill
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val NAME_LINES = 2

/** The mods this run in load order, as the deck's Loadout shows them, and how the last report went. */
@Composable
fun RunPanel(mods: ActiveMods, status: ReportStatus?, modifier: Modifier = Modifier) {
    FsCard(modifier = modifier) {
        when (status) {
            is ReportStatus.Saved -> StatusBanner(
                tone = StatusTone.Info,
                message = stringResource(R.string.ingame_report_saved, status.fileName),
            )
            ReportStatus.Failed -> StatusBanner(tone = StatusTone.Error, message = stringResource(R.string.ingame_report_failed))
            null -> Unit
        }
        when (mods) {
            ActiveMods.Loading -> Unit
            ActiveMods.None -> RunNote(stringResource(R.string.ingame_mods_none))
            ActiveMods.Unknown -> RunNote(stringResource(R.string.ingame_mods_unknown))
            is ActiveMods.On -> LazyColumn(
                verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
                modifier = Modifier.fillMaxWidth(),
            ) {
                itemsIndexed(mods.names, key = { _, name -> name }) { i, name -> RunModRow(position = i + 1, name = name) }
            }
        }
    }
}

@Composable
private fun RunNote(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = FsTheme.typography.body,
        color = FsTheme.colors.textSecondary,
        modifier = modifier.padding(FsTheme.spacing.sm),
    )
}

/** Place and name, as on the deck's Loadout; not a control. */
@Composable
private fun RunModRow(position: Int, name: String, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.focus.minTarget)
            .padding(horizontal = FsTheme.spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
    ) {
        Text(
            text = stringResource(R.string.loadout_tile_position, position),
            style = FsTheme.typography.title,
            color = FsTheme.colors.accent,
        )
        Text(
            text = name,
            style = FsTheme.typography.body,
            color = FsTheme.colors.textPrimary,
            maxLines = NAME_LINES,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
    }
}

/** "Quit to mods? Unsaved progress is lost." The answers are the deck's two buttons. */
@Composable
fun QuitConfirmPanel(modifier: Modifier = Modifier) {
    FsCard(modifier = modifier) {
        Column(
            modifier = Modifier.verticalScroll(rememberScrollState()).padding(FsTheme.spacing.sm),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            Text(
                text = stringResource(R.string.ingame_quit_confirm_title),
                style = FsTheme.typography.title,
                color = FsTheme.colors.textPrimary,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text = stringResource(R.string.ingame_quit_confirm_message),
                style = FsTheme.typography.body,
                color = FsTheme.colors.warning,
            )
        }
    }
}

/** What went wrong, one choice; Save report and Cancel are the deck's two buttons. */
@Composable
fun ReportPanel(report: InGamePanel.Report, onPick: (ProblemKind) -> Unit, modifier: Modifier = Modifier) {
    FsCard(modifier = modifier) {
        LazyColumn(
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
            modifier = Modifier.fillMaxWidth().selectableGroup(),
        ) {
            item(key = KEY_REPORT_TITLE) {
                Text(
                    text = stringResource(R.string.ingame_report_title),
                    style = FsTheme.typography.title,
                    color = FsTheme.colors.textPrimary,
                    modifier = Modifier.padding(FsTheme.spacing.sm).semantics { heading() },
                )
            }
            item(key = KEY_REPORT_MESSAGE) { RunNote(stringResource(R.string.ingame_report_message)) }
            itemsIndexed(ProblemKind.entries, key = { _, kind -> kind.key }) { _, kind ->
                ProblemChoice(
                    text = stringResource(kind.labelRes),
                    selected = report.problem == kind,
                    enabled = !report.saving,
                    onClick = { onPick(kind) },
                )
            }
        }
    }
}

/** A radio-like row, touch only, styled like the deck's selected tab. */
@Composable
private fun ProblemChoice(text: String, selected: Boolean, enabled: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    val fill = if (selected) {
        FsFill(top = colors.glassHigh, border = colors.accent)
    } else {
        FsFill(top = Color.Transparent, border = colors.glassBorder)
    }
    Box(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.focus.minTarget)
            .fsFill(fill, FsTheme.shapes.medium)
            .focusProperties { canFocus = false }
            .bringIntoViewOnFocus()
            .selectable(
                selected = selected,
                enabled = enabled,
                interactionSource = null,
                indication = ripple(),
                role = Role.RadioButton,
                onClick = onClick,
            )
            .padding(horizontal = FsTheme.spacing.lg, vertical = FsTheme.spacing.sm),
        contentAlignment = Alignment.CenterStart,
    ) {
        Text(
            text = text,
            style = FsTheme.typography.body,
            color = if (selected) colors.textPrimary else colors.textSecondary,
        )
    }
}

private const val KEY_REPORT_TITLE = "report-title"
private const val KEY_REPORT_MESSAGE = "report-message"

@FsPreviews
@Composable
private fun ReportPanelPreview() {
    FsTheme {
        ReportPanel(
            report = InGamePanel.Report(problem = ProblemKind.Sound),
            onPick = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun RunPanelSavedPreview() {
    FsTheme {
        RunPanel(
            mods = ActiveMods.On(listOf(stringResource(R.string.preview_mod_name))),
            status = ReportStatus.Saved(stringResource(R.string.preview_report_name)),
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}
