package jr.brian.faceship.home

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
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
import jr.brian.faceship.R
import jr.brian.faceship.safemode.LastCrash
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeUiState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val KEY_CRASH = "crash"

/** The last mod turned on, while it is still on: the one the banner offers to turn off. */
fun modToTurnOff(lastEnabledMod: String?, mods: List<ModItem>): String? =
    lastEnabledMod?.takeIf { name -> mods.any { it.enabled && it.name == name } }

/**
 * The crash banner under Play while the last run's crash is not dealt with. Focus on it clears
 * the bottom screen's mod, as on the other banners.
 */
fun LazyListScope.crashBannerItem(
    safeMode: SafeModeUiState,
    mods: List<ModItem>,
    canPlay: Boolean,
    onIntent: (SafeModeIntent) -> Unit,
    onModsIntent: (ModsIntent) -> Unit,
) {
    val crash = safeMode.crash ?: return
    item(key = KEY_CRASH) {
        CrashBanner(
            crash = crash,
            modsOn = mods.any { it.enabled },
            canPlay = canPlay,
            turnOffMod = modToTurnOff(safeMode.lastEnabledMod, mods),
            reportOpen = safeMode.report != null,
            onIntent = onIntent,
            modifier = Modifier.selectOnFocus(null, onModsIntent),
        )
    }
}

/**
 * The crash banner scrolls into view when it shows (its first action takes focus itself), focus
 * goes back to [primary] once it is dealt with, and the report opens over the screen.
 */
@Composable
fun SafeModeEffects(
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
                primary.requestFocus()
            }
        }
    }
    safeMode.report?.let { report ->
        CrashReportDialog(report = report, onClose = { onIntent(SafeModeIntent.CloseReport) })
    }
}

/**
 * The banner's actions in order: play once without mods (while any are on and the game can
 * start), turn off the last mod turned on (while known and on), read the report (when the game
 * wrote one), then dismiss, always last.
 */
fun crashBannerActions(
    modsOn: Boolean,
    canPlay: Boolean,
    turnOffMod: String?,
    hasReport: Boolean,
): List<CrashAction> = buildList {
    if (modsOn && canPlay) add(CrashAction(R.string.safe_mode_play_without_mods, SafeModeIntent.Play(noMods = true)))
    if (turnOffMod != null) add(CrashAction(R.string.safe_mode_turn_off, SafeModeIntent.TurnOffMod(turnOffMod), turnOffMod))
    if (hasReport) add(CrashAction(R.string.safe_mode_view_report, SafeModeIntent.ViewReport))
    add(CrashAction(R.string.safe_mode_dismiss, SafeModeIntent.Dismiss))
}

/** One banner button: its label (with [labelArg] when the label names a mod) and what it does. */
data class CrashAction(
    @param:StringRes val labelRes: Int,
    val intent: SafeModeIntent,
    val labelArg: String? = null,
)

/**
 * The last run crashed: the [crashBannerActions], which wrap onto more lines when they don't fit.
 * The first action takes focus when the banner shows, and View crash report takes it back when
 * the report closes. Left and right move along the actions and stop at the ends; up and down
 * leave the banner from whichever line focus is on.
 */
@Composable
fun CrashBanner(
    crash: LastCrash,
    modsOn: Boolean,
    turnOffMod: String?,
    onIntent: (SafeModeIntent) -> Unit,
    modifier: Modifier = Modifier,
    canPlay: Boolean = true,
    reportOpen: Boolean = false,
) {
    val actions = crashBannerActions(modsOn, canPlay, turnOffMod, hasReport = crash.reportName != null)
    val message = when {
        turnOffMod != null -> stringResource(R.string.safe_mode_message_last_mod, turnOffMod)
        modsOn -> stringResource(R.string.safe_mode_message_mods)
        else -> stringResource(R.string.safe_mode_message_no_mods)
    }
    val requesters = remember(actions.size) { List(actions.size) { FocusRequester() } }
    LaunchedEffect(Unit) { requesters.first().requestFocus() }
    ReportClosedFocus(reportOpen = reportOpen, target = requesters.getOrNull(actions.indexOfFirst { it.intent == SafeModeIntent.ViewReport }))
    StatusBanner(
        tone = StatusTone.Error,
        title = stringResource(R.string.safe_mode_title),
        message = message,
        modifier = modifier,
        action = {
            CrashBannerActions(actions = actions, requesters = requesters, onIntent = onIntent)
        },
    )
}

@Composable
private fun CrashBannerActions(
    actions: List<CrashAction>,
    requesters: List<FocusRequester>,
    onIntent: (SafeModeIntent) -> Unit,
) {
    val focusManager = LocalFocusManager.current
    var focused by remember { mutableIntStateOf(0) }
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        modifier = Modifier.onPreviewKeyEvent { event ->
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
            target?.requestFocus()
        }
    }
}

@FsPreviews
@Composable
private fun CrashBannerPreview() {
    FsTheme {
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            CrashBanner(
                crash = LastCrash(reportName = PREVIEW_REPORT, atMillis = 0L),
                modsOn = true,
                turnOffMod = stringResource(R.string.preview_mod_name),
                onIntent = {},
            )
            CrashBanner(
                crash = LastCrash(reportName = null, atMillis = 0L),
                modsOn = false,
                turnOffMod = null,
                onIntent = {},
            )
        }
    }
}

internal const val PREVIEW_REPORT = "crash-20261214-101500.txt"
