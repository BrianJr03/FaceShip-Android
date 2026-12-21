package jr.brian.faceship.settings

import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.themeart.ThemeArt
import jr.brian.faceship.themeart.ThemeArtFailure
import jr.brian.faceship.themeart.ThemeArtState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.components.FsSwitchRow
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.roundToInt

internal const val PREVIEW_ART_PROGRESS = 0.4f
private const val PREVIEW_ART_BYTES = 2_400_000L
private const val PERCENT = 100

/** What shows under the Galaxy row about its art; each kind lays out its own controls. */
private enum class ArtStatus { Hidden, Building, Partial, Failed }

private fun SettingsUiState.artStatus(): ArtStatus {
    val galaxy = theme == ThemeChoice.Galaxy
    return when (val art = themeArt) {
        is ThemeArtState.Building -> ArtStatus.Building
        is ThemeArtState.Failed -> if (galaxy) ArtStatus.Failed else ArtStatus.Hidden
        is ThemeArtState.Ready -> if (galaxy && useGameArt && art.partial) ArtStatus.Partial else ArtStatus.Hidden
        ThemeArtState.None -> ArtStatus.Hidden
    }
}

/** Build (or Rebuild) shows when no build runs and none just failed (that one has Retry). */
private fun SettingsUiState.showsBuildRow(): Boolean =
    showsThemeArtRows && themeArt !is ThemeArtState.Building && themeArt !is ThemeArtState.Failed

/**
 * The Galaxy theme's art, under its row: a build's progress with Cancel, a partial note, or a
 * failure with Retry; then, while Galaxy is in use or art is saved, Rebuild (or Get), Clear
 * (pressed twice, the first press says how much it frees) and "Use game art". A control that
 * goes away while focused hands focus to Cancel or Retry, else Rebuild, else [galaxyRow].
 */
@Composable
internal fun ThemeArtRows(
    state: SettingsUiState,
    onIntent: (SettingsIntent) -> Unit,
    galaxyRow: FocusRequester,
    modifier: Modifier = Modifier,
) {
    val status = state.artStatus()
    val buildRow = state.showsBuildRow()
    val clearRow = state.showsThemeArtRows && state.themeArt is ThemeArtState.Ready
    val action = remember { FocusRequester() }
    val rebuild = remember { FocusRequester() }
    val handoff = remember { FocusHandoff() }
    val layout = listOf(status, buildRow, clearRow, state.showsThemeArtRows)
    handoff.layout = layout
    LaunchedEffect(layout) {
        withFrameNanos { }
        handoff.settle()
    }
    val target by rememberUpdatedState(
        when {
            status == ArtStatus.Building || status == ArtStatus.Failed -> action
            buildRow -> rebuild
            else -> galaxyRow
        },
    )
    LaunchedEffect(handoff.dropped) {
        if (handoff.dropped == 0) return@LaunchedEffect
        withFrameNanos { }
        runCatching { target.requestFocus() }
    }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(start = FsTheme.spacing.lg)
            .onFocusChanged { handoff.onFocusChanged(it.hasFocus) },
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
    ) {
        when (status) {
            ArtStatus.Building -> BuildingStatus(
                progress = (state.themeArt as? ThemeArtState.Building)?.progress ?: 0f,
                onCancel = { onIntent(SettingsIntent.CancelThemeArt) },
                cancelFocus = action,
            )
            ArtStatus.Partial -> StatusBanner(
                tone = StatusTone.Info,
                message = stringResource(R.string.settings_theme_art_partial),
            )
            ArtStatus.Failed -> FailedStatus(
                reason = (state.themeArt as? ThemeArtState.Failed)?.reason ?: ThemeArtFailure.NOT_SAVED,
                onRetry = { onIntent(SettingsIntent.BuildThemeArt) },
                retryFocus = action,
            )
            ArtStatus.Hidden -> Unit
        }
        if (buildRow) {
            val ready = state.themeArt is ThemeArtState.Ready
            FsFocusRow(onClick = { onIntent(SettingsIntent.BuildThemeArt) }, modifier = Modifier.focusRequester(rebuild)) {
                FsRowText(
                    title = stringResource(if (ready) R.string.settings_theme_art_rebuild_title else R.string.settings_theme_art_build_title),
                    description = stringResource(
                        if (ready) R.string.settings_theme_art_rebuild_description else R.string.settings_theme_art_build_description,
                    ),
                )
            }
        }
        if (clearRow) ClearArtRow(confirmBytes = state.confirmClearArt, onClick = { onIntent(SettingsIntent.ClearThemeArt) })
        if (state.showsThemeArtRows) {
            FsSwitchRow(
                title = stringResource(R.string.settings_use_game_art_title),
                description = stringResource(R.string.settings_use_game_art_description),
                checked = state.useGameArt,
                onCheckedChange = { onIntent(SettingsIntent.SetUseGameArt(it)) },
            )
        }
    }
}

@Composable
private fun BuildingStatus(progress: Float, onCancel: () -> Unit, cancelFocus: FocusRequester, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Column(
        modifier = modifier.padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.xs),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        Text(
            text = stringResource(R.string.settings_theme_art_building, (progress * PERCENT).roundToInt()),
            style = FsTheme.typography.body,
            color = colors.textPrimary,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        LinearProgressIndicator(
            progress = { progress },
            color = colors.accent,
            trackColor = colors.surfaceHigh,
            modifier = Modifier.fillMaxWidth(),
        )
        FsButton(
            text = stringResource(R.string.settings_theme_art_cancel),
            onClick = onCancel,
            style = FsButtonStyle.Secondary,
            modifier = Modifier.focusRequester(cancelFocus),
        )
    }
}

@Composable
private fun FailedStatus(reason: ThemeArtFailure, onRetry: () -> Unit, retryFocus: FocusRequester, modifier: Modifier = Modifier) {
    StatusBanner(
        modifier = modifier,
        tone = StatusTone.Error,
        message = stringResource(
            when (reason) {
                ThemeArtFailure.NO_GAME_FILES -> R.string.settings_theme_art_no_game_files
                ThemeArtFailure.NOTHING_FOUND -> R.string.settings_theme_art_nothing_found
                ThemeArtFailure.NOT_SAVED -> R.string.settings_theme_art_not_saved
            },
        ),
        action = {
            FsButton(
                text = stringResource(R.string.settings_theme_art_retry),
                onClick = onRetry,
                style = FsButtonStyle.Secondary,
                modifier = Modifier.focusRequester(retryFocus),
            )
        },
    )
}

/** Says what it frees once pressed; [confirmBytes] is set between the two presses. */
@Composable
private fun ClearArtRow(confirmBytes: Long?, onClick: () -> Unit) {
    val context = LocalContext.current
    FsFocusRow(onClick = onClick) {
        if (confirmBytes == null) {
            FsRowText(
                title = stringResource(R.string.settings_theme_art_clear_title),
                description = stringResource(R.string.settings_theme_art_clear_description),
            )
        } else {
            FsRowText(
                title = stringResource(
                    R.string.settings_theme_art_clear_confirm_title,
                    Formatter.formatShortFileSize(context, confirmBytes),
                ),
                description = stringResource(R.string.settings_theme_art_clear_confirm_description),
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
    }
}

/**
 * Notices a focused control leaving: focus lost while [layout] differs from when it was gained.
 * [layout] is set during composition, which runs before the removed control lets focus go.
 */
@Stable
private class FocusHandoff {
    var layout: Any? = null
    private var heldIn: Any? = null
    var dropped by mutableIntStateOf(0)
        private set

    /** A frame after [layout] changed: focus that stayed now belongs to the new layout. */
    fun settle() {
        if (heldIn != null) heldIn = layout
    }

    fun onFocusChanged(hasFocus: Boolean) {
        if (hasFocus) {
            if (heldIn == null) heldIn = layout
            return
        }
        if (heldIn != null && heldIn != layout) dropped++
        heldIn = null
    }
}

/**
 * "Galaxy theme ready." for each build the player watched that ended with art ([readyCount] goes
 * up), shown once by the top screen's Settings. A count from before this showed is not repeated.
 */
@Composable
fun ThemeArtReadySnackbar(readyCount: Int, modifier: Modifier = Modifier) {
    val host = remember { SnackbarHostState() }
    var seen by remember { mutableIntStateOf(readyCount) }
    val message = stringResource(R.string.settings_theme_art_ready)
    LaunchedEffect(readyCount) {
        if (readyCount <= seen) return@LaunchedEffect
        seen = readyCount
        host.showSnackbar(message)
    }
    SnackbarHost(hostState = host, modifier = modifier) { data ->
        StatusBanner(tone = StatusTone.Info, message = data.visuals.message)
    }
}

internal fun previewGameFiles() = GameDataStatus(
    gameFiles = GameFolder(present = true, path = "extracted"),
    driver = DriverPackageStatus.None,
    driverPath = "driver",
    hdPack = HdPackStatus(present = false, path = "hd/pack", sizeBytes = 0L),
    crashReports = emptyList(),
)

@Composable
private fun ThemeArtRowsPreview(state: SettingsUiState) {
    FsTheme(theme = ThemeChoice.Galaxy) {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            ThemeArtRows(state = state, onIntent = {}, galaxyRow = remember { FocusRequester() })
        }
    }
}

@FsPreviews
@Composable
private fun ThemeArtRowsBuildingPreview() {
    ThemeArtRowsPreview(
        SettingsUiState(theme = ThemeChoice.Galaxy, files = previewGameFiles(), themeArt = ThemeArtState.Building(PREVIEW_ART_PROGRESS)),
    )
}

@FsPreviews
@Composable
private fun ThemeArtRowsPartialPreview() {
    ThemeArtRowsPreview(
        SettingsUiState(
            theme = ThemeChoice.Galaxy,
            files = previewGameFiles(),
            themeArt = ThemeArtState.Ready(ThemeArt(logo = "logo.png"), partial = true),
            confirmClearArt = PREVIEW_ART_BYTES,
        ),
    )
}

@FsPreviews
@Composable
private fun ThemeArtRowsFailedPreview() {
    ThemeArtRowsPreview(
        SettingsUiState(
            theme = ThemeChoice.Galaxy,
            files = previewGameFiles(),
            themeArt = ThemeArtState.Failed(ThemeArtFailure.NOTHING_FOUND),
            useGameArt = false,
        ),
    )
}
