package jr.brian.faceship.ingame

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.dual.TouchActionButton
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.system.safeDrawingAboveGestures
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** The home deck's Play weight, so Quit to mods sits where Play does and is as big. */
private const val PRIMARY_WEIGHT = 1.4f

/**
 * The run deck while the game runs: the home control deck's look with this run's mods and time
 * played, Report a problem, and Quit to mods where the deck's Play sits. On the bottom screen it
 * is touch only (SDL owns the gamepad on the top screen); as the one screen's [PauseOverlay] it
 * takes the gamepad too and adds Back to game ([onResume]).
 */
@Composable
fun InGameScreen(
    state: InGameUiState,
    onIntent: (InGameIntent) -> Unit,
    modifier: Modifier = Modifier,
    onResume: (() -> Unit)? = null,
) {
    NebulaBackground(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawingAboveGestures)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        ) {
            RunHeader(playedMillis = state.playedMillis, modifier = Modifier.fillMaxWidth())
            val panel = Modifier.weight(1f).fillMaxWidth()
            when (val shown = state.panel) {
                InGamePanel.Run -> RunPanel(mods = state.mods, status = state.reportStatus, modifier = panel)
                InGamePanel.ConfirmQuit -> QuitConfirmPanel(modifier = panel)
                is InGamePanel.Report -> ReportPanel(
                    report = shown,
                    onPick = { onIntent(InGameIntent.PickProblem(it)) },
                    modifier = panel,
                )
            }
            RunActions(state = state, onIntent = onIntent, onResume = onResume, modifier = Modifier.fillMaxWidth())
        }
    }
}

/** "This run" and the time played, ticking. */
@Composable
fun RunHeader(playedMillis: Long, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = stringResource(R.string.ingame_run_title),
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        val time = formatPlayTime(
            millis = playedMillis,
            minutesPattern = stringResource(R.string.ingame_time_minutes),
            hoursPattern = stringResource(R.string.ingame_time_hours),
        )
        Text(
            text = stringResource(R.string.ingame_time_played, time),
            style = FsTheme.typography.title,
            color = FsTheme.colors.accent,
        )
    }
}

/**
 * Two equal-height buttons, the primary one in the home deck's Play place and size; Back to game
 * before them while [onResume] is given and no question is open.
 */
@Composable
private fun RunActions(
    state: InGameUiState,
    onIntent: (InGameIntent) -> Unit,
    modifier: Modifier = Modifier,
    onResume: (() -> Unit)? = null,
) {
    val report = state.panel as? InGamePanel.Report
    val secondary: RunAction
    val primary: RunAction
    when {
        state.confirmingQuit -> {
            secondary = RunAction(R.string.ingame_quit_confirm_no, InGameIntent.CancelQuit)
            primary = RunAction(R.string.ingame_quit_confirm_yes, InGameIntent.ConfirmQuit)
        }
        report != null -> {
            secondary = RunAction(R.string.ingame_report_cancel, InGameIntent.CancelReport, enabled = !report.saving)
            primary = RunAction(
                if (report.saving) R.string.ingame_report_saving else R.string.ingame_report_save,
                InGameIntent.SaveReport,
                enabled = report.problem != null && !report.saving,
            )
        }
        else -> {
            secondary = RunAction(R.string.ingame_report, InGameIntent.OpenReport, enabled = !state.quitting)
            primary = RunAction(
                if (state.quitting) R.string.ingame_quitting else R.string.ingame_quit,
                InGameIntent.RequestQuit,
                enabled = !state.quitting,
            )
        }
    }
    Row(
        modifier = modifier.height(IntrinsicSize.Min),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
    ) {
        if (onResume != null && state.panel == InGamePanel.Run) {
            TouchActionButton(
                text = stringResource(R.string.ingame_resume),
                onClick = onResume,
                enabled = !state.quitting,
                compact = true,
                modifier = Modifier.weight(1f).fillMaxHeight(),
            )
        }
        if (onResume != null && state.panel == InGamePanel.Run && state.touchLayoutEditable) {
            TouchActionButton(
                text = stringResource(R.string.ingame_edit_touch),
                onClick = { onIntent(InGameIntent.EditTouchLayout) },
                enabled = !state.quitting,
                compact = true,
                modifier = Modifier.weight(1f).fillMaxHeight(),
            )
        }
        TouchActionButton(
            text = stringResource(secondary.labelRes),
            onClick = { onIntent(secondary.intent) },
            enabled = secondary.enabled,
            compact = true,
            modifier = Modifier.weight(1f).fillMaxHeight(),
        )
        TouchActionButton(
            text = stringResource(primary.labelRes),
            onClick = { onIntent(primary.intent) },
            enabled = primary.enabled,
            primary = true,
            compact = true,
            modifier = Modifier.weight(PRIMARY_WEIGHT).fillMaxHeight(),
        )
    }
}

private class RunAction(val labelRes: Int, val intent: InGameIntent, val enabled: Boolean = true)

@Composable
private fun previewMods(): ActiveMods =
    ActiveMods.On(listOf(stringResource(R.string.preview_mod_name), stringResource(R.string.preview_mod_name_2)))

@FsPreviews
@Composable
private fun InGameScreenRunPreview() {
    FsTheme(animateStars = false) {
        InGameScreen(
            state = InGameUiState(mods = previewMods(), playedMillis = 754_000L, reportStatus = ReportStatus.Failed),
            onIntent = {},
        )
    }
}

@FsPreviews
@Composable
private fun InGameScreenConfirmPreview() {
    FsTheme(animateStars = false) {
        InGameScreen(
            state = InGameUiState(mods = ActiveMods.None, playedMillis = 4_000_000L, panel = InGamePanel.ConfirmQuit),
            onIntent = {},
        )
    }
}

@FsPreviews
@Composable
private fun InGameScreenReportPreview() {
    FsTheme(animateStars = false) {
        InGameScreen(
            state = InGameUiState(
                mods = previewMods(),
                playedMillis = 61_000L,
                panel = InGamePanel.Report(problem = ProblemKind.Graphics),
            ),
            onIntent = {},
        )
    }
}
