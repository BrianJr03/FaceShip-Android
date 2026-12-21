package jr.brian.faceship.deck

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.home.CrashReportDialog
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.safemode.CrashAction
import jr.brian.faceship.safemode.CrashSuggestion
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeUiState
import jr.brian.faceship.safemode.crashSuggestion
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import jr.brian.faceship.ui.theme.toneContainer

/**
 * The scroll goes to the top when the crash card shows (its first action takes focus itself),
 * focus goes back to [primary] (Play) once it is dealt with, and the report opens over the screen.
 */
@Composable
fun CrashCardEffects(
    safeMode: SafeModeUiState,
    primary: FocusRequester,
    listState: LazyListState,
    onIntent: (SafeModeIntent) -> Unit,
) {
    val reducedMotion = FsTheme.motion.reduced
    val visible = safeMode.crash != null
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(visible) {
        when {
            visible -> {
                shown = true
                if (reducedMotion) listState.scrollToItem(0) else listState.animateScrollToItem(0)
            }
            shown -> {
                shown = false
                // The hero (and Play) comes back in place of the card at the next layout.
                withFrameNanos { }
                runCatching { primary.requestFocus() }
            }
        }
    }
    safeMode.report?.let { report ->
        CrashReportDialog(report = report, onClose = { onIntent(SafeModeIntent.CloseReport) })
    }
}

/**
 * The last run crashed: shown in the hero's place with the [CrashSuggestion]'s actions, the safest
 * first and focused. B is Keep my mods (dismiss): nothing saved changes, the card goes, and the
 * suggestion with it. Left and right move along the actions and stop at the ends; up and down
 * leave the card from whichever line focus is on.
 */
@Composable
fun CrashCard(
    suggestion: CrashSuggestion,
    onIntent: (SafeModeIntent) -> Unit,
    modifier: Modifier = Modifier,
    reportOpen: Boolean = false,
    takeFocus: Boolean = true,
) {
    val actions = suggestion.actions
    val message = when {
        suggestion.suspect != null -> stringResource(R.string.safe_mode_message_suspect, suggestion.suspect)
        suggestion.modsOn -> stringResource(R.string.safe_mode_message_mods)
        else -> stringResource(R.string.safe_mode_message_no_mods)
    }
    val requesters = remember(actions.size) { List(actions.size) { FocusRequester() } }
    if (takeFocus) {
        LaunchedEffect(Unit) { runCatching { requesters.first().requestFocus() } }
    }
    ReportClosedFocus(reportOpen = reportOpen, target = requesters.getOrNull(actions.indexOfFirst { it.intent == SafeModeIntent.ViewReport }))
    BackHandler(enabled = !reportOpen) { onIntent(SafeModeIntent.Dismiss) }
    val colors = FsTheme.colors
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(FsTheme.shapes.large)
            .background(colors.toneContainer(colors.danger))
            .padding(FsTheme.spacing.xl)
            .semantics { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        Text(text = stringResource(R.string.status_error), style = FsTheme.typography.label, color = colors.danger)
        Text(
            text = stringResource(R.string.safe_mode_title),
            style = FsTheme.typography.display,
            color = colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        Text(text = message, style = FsTheme.typography.body, color = colors.textSecondary)
        CrashCardActions(
            actions = actions,
            requesters = requesters,
            onIntent = onIntent,
            modifier = Modifier.padding(top = FsTheme.spacing.md),
        )
    }
}

@Composable
private fun CrashCardActions(
    actions: List<CrashAction>,
    requesters: List<FocusRequester>,
    onIntent: (SafeModeIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    val focusManager = LocalFocusManager.current
    var focused by remember { mutableIntStateOf(0) }
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        modifier = modifier.onPreviewKeyEvent { event ->
            if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            // Search from the top or bottom line, so a wrapped line is never the next stop.
            val (from, direction) = when (event.key) {
                Key.DirectionUp -> requesters.first() to FocusDirection.Up
                Key.DirectionDown -> requesters.last() to FocusDirection.Down
                else -> return@onPreviewKeyEvent false
            }
            val current = requesters.getOrNull(focused)
            from.requestFocus()
            if (!focusManager.moveFocus(direction)) current?.requestFocus()
            true
        },
    ) {
        actions.forEachIndexed { i, action ->
            FsButton(
                text = if (action.labelArg != null) {
                    stringResource(action.labelRes, action.labelArg)
                } else {
                    stringResource(action.labelRes)
                },
                onClick = { onIntent(action.intent) },
                style = if (i == 0) FsButtonStyle.Primary else FsButtonStyle.Secondary,
                modifier = Modifier
                    .focusRequester(requesters[i])
                    .focusProperties {
                        left = requesters.getOrNull(i - 1) ?: FocusRequester.Cancel
                        right = requesters.getOrNull(i + 1) ?: FocusRequester.Cancel
                    }
                    .onFocusChanged { if (it.isFocused) focused = i }
                    .bringIntoViewOnFocus(),
            )
        }
    }
}

/** Focus back on [target] (View crash report) once the report over the screen closes. */
@Composable
private fun ReportClosedFocus(reportOpen: Boolean, target: FocusRequester?) {
    var wasOpen by remember { mutableStateOf(false) }
    LaunchedEffect(reportOpen) {
        if (reportOpen) {
            wasOpen = true
        } else if (wasOpen) {
            wasOpen = false
            target?.let { runCatching { it.requestFocus() } }
        }
    }
}

@FsPreviews
@Composable
private fun CrashCardSuspectPreview() {
    FsTheme {
        NebulaBackground {
            val name = stringResource(R.string.preview_mod_name)
            CrashCard(
                suggestion = crashSuggestion(
                    lastEnabledMod = name,
                    mods = listOf(ModItem(name, enabled = true, position = 1)),
                    canPlay = true,
                    hasReport = true,
                ),
                onIntent = {},
                takeFocus = false,
                modifier = Modifier.padding(FsTheme.spacing.xl),
            )
        }
    }
}

@FsPreviews
@Composable
private fun CrashCardNoModsPreview() {
    FsTheme {
        NebulaBackground {
            CrashCard(
                suggestion = crashSuggestion(lastEnabledMod = null, mods = emptyList(), canPlay = true, hasReport = false),
                onIntent = {},
                takeFocus = false,
                modifier = Modifier.padding(FsTheme.spacing.xl),
            )
        }
    }
}
