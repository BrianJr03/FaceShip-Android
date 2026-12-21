package jr.brian.faceship.home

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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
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
 * The last run crashed: play once without mods (while any are on and the game can start), turn off the last mod turned
 * on (while known and on), read the report (when the game wrote one), or dismiss. The first
 * action takes focus when the banner shows.
 */
@Composable
fun CrashBanner(
    crash: LastCrash,
    modsOn: Boolean,
    turnOffMod: String?,
    onIntent: (SafeModeIntent) -> Unit,
    modifier: Modifier = Modifier,
    canPlay: Boolean = true,
) {
    val actions = buildList {
        if (modsOn && canPlay) add(stringResource(R.string.safe_mode_play_without_mods) to SafeModeIntent.Play(noMods = true))
        if (turnOffMod != null) add(stringResource(R.string.safe_mode_turn_off, turnOffMod) to SafeModeIntent.TurnOffMod(turnOffMod))
        if (crash.reportName != null) add(stringResource(R.string.safe_mode_view_report) to SafeModeIntent.ViewReport)
        add(stringResource(R.string.safe_mode_dismiss) to SafeModeIntent.Dismiss)
    }
    val message = when {
        turnOffMod != null -> stringResource(R.string.safe_mode_message_last_mod, turnOffMod)
        modsOn -> stringResource(R.string.safe_mode_message_mods)
        else -> stringResource(R.string.safe_mode_message_no_mods)
    }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    StatusBanner(
        tone = StatusTone.Error,
        title = stringResource(R.string.safe_mode_title),
        message = message,
        modifier = modifier,
        action = {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
                verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            ) {
                actions.forEachIndexed { i, (label, intent) ->
                    val first = i == 0
                    FsButton(
                        text = label,
                        onClick = { onIntent(intent) },
                        style = if (first) FsButtonStyle.Primary else FsButtonStyle.Secondary,
                        modifier = (if (first) Modifier.focusRequester(focus) else Modifier).bringIntoViewOnFocus(),
                    )
                }
            }
        },
    )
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
