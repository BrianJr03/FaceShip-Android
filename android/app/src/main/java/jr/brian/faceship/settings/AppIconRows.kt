package jr.brian.faceship.settings

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.appicon.AppIconNotice
import jr.brian.faceship.appicon.AppIconStatus
import jr.brian.faceship.appicon.PinConfirm
import jr.brian.faceship.appicon.StarshipArt
import jr.brian.faceship.appicon.StarshipPress
import jr.brian.faceship.appicon.starshipPress
import jr.brian.faceship.themeart.ThemeArt
import jr.brian.faceship.themeart.ThemeArtFailure
import jr.brian.faceship.themeart.ThemeArtState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.focus.FocusHandoff
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Appearance's App icon group: the Planet (in the APK) and the Starship (a home screen shortcut
 * drawn on this device from the player's game files) side by side, then what the Starship needs
 * or what just happened. [gamepad] is the top screen's list, which puts focus back on the Starship
 * after the launcher's confirmation closes; [onBottomScreen] is the deck on the second display.
 * [onGoToGameFiles] takes the player to the Game files row.
 */
@Composable
internal fun ColumnScope.AppIconRows(
    state: SettingsUiState,
    onIntent: (SettingsIntent) -> Unit,
    onGoToGameFiles: () -> Unit,
    gamepad: Boolean,
    onBottomScreen: Boolean,
) {
    val art = state.starshipArt
    val icon = state.appIcon
    val starship = remember { FocusRequester() }
    val firstRefocus = remember { icon.refocus }
    LaunchedEffect(icon.refocus) {
        if (!gamepad || icon.refocus == firstRefocus) return@LaunchedEffect
        withFrameNanos { }
        runCatching { starship.requestFocus() }
    }
    val pressStarship = {
        if (starshipPress(art, icon) == StarshipPress.GoToGameFiles) onGoToGameFiles()
        onIntent(SettingsIntent.PressStarship(onBottomScreen))
    }
    Text(
        text = stringResource(R.string.settings_app_icon_title),
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = Modifier.padding(start = FsTheme.spacing.md, top = FsTheme.spacing.sm),
    )
    Text(
        text = stringResource(R.string.settings_app_icon_note),
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = Modifier.padding(horizontal = FsTheme.spacing.md),
    )
    AppIconChoices(
        art = art,
        icon = icon,
        onPlanet = { onIntent(SettingsIntent.PressPlanet) },
        onStarship = pressStarship,
        starship = starship,
    )
    Text(
        text = stringResource(R.string.settings_app_icon_never_shared),
        style = FsTheme.typography.label,
        color = FsTheme.colors.textTertiary,
        modifier = Modifier.padding(horizontal = FsTheme.spacing.md),
    )
    AppIconStatusArea(
        art = art,
        icon = icon,
        onIntent = onIntent,
        onStarship = pressStarship,
        onGoToGameFiles = {
            onGoToGameFiles()
            onIntent(SettingsIntent.Refresh)
        },
        starship = starship,
    )
}

@Composable
private fun AppIconChoices(
    art: StarshipArt,
    icon: AppIconStatus,
    onPlanet: () -> Unit,
    onStarship: () -> Unit,
    starship: FocusRequester,
    modifier: Modifier = Modifier,
) {
    val tile = Modifier.widthIn(max = FsTheme.sky.appIconTile).fillMaxHeight()
    val available = art !is StarshipArt.NeedsGameFiles && art != StarshipArt.Checking && art != StarshipArt.NoShip
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(IntrinsicSize.Min)
            .padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.sm),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
    ) {
        AppIconTile(
            title = stringResource(R.string.settings_app_icon_planet),
            caption = stringResource(R.string.settings_app_icon_planet_caption),
            selected = !icon.pinned,
            available = true,
            role = Role.RadioButton,
            onClick = onPlanet,
            modifier = Modifier.weight(1f, fill = false).then(tile),
        ) { PlanetIconPreview() }
        val onHome = stringResource(R.string.settings_app_icon_on_home)
        AppIconTile(
            title = stringResource(R.string.settings_app_icon_starship),
            caption = when {
                icon.pinned -> onHome
                art == StarshipArt.NeedsGameFiles -> stringResource(R.string.settings_app_icon_needs_game_files)
                art == StarshipArt.Checking -> stringResource(R.string.settings_files_checking)
                else -> stringResource(R.string.settings_app_icon_starship_caption)
            },
            selected = icon.pinned,
            available = available,
            role = Role.Button,
            onClick = onStarship,
            stateLabel = if (icon.pinned) onHome else null,
            modifier = Modifier.weight(1f, fill = false).then(tile).focusRequester(starship),
        ) { StarshipIconPreview(path = (art as? StarshipArt.Ready)?.path, available = available) }
    }
}

/**
 * Under the choices: a build's progress with Cancel, a failure with Retry, the way to set up the
 * game files or save the picture, a line on what pressing the Starship does, and the last result.
 * A control that goes away while focused hands focus back to the Starship.
 */
@Composable
private fun AppIconStatusArea(
    art: StarshipArt,
    icon: AppIconStatus,
    onIntent: (SettingsIntent) -> Unit,
    onStarship: () -> Unit,
    onGoToGameFiles: () -> Unit,
    starship: FocusRequester,
    modifier: Modifier = Modifier,
) {
    val handoff = remember { FocusHandoff() }
    val action = remember { FocusRequester() }
    val unsupported = !icon.supported && !icon.pinned && art is StarshipArt.Ready
    val layout = listOf(art::class, icon.notice, unsupported, icon.pinned, icon.confirming)
    handoff.layout = layout
    LaunchedEffect(layout) {
        withFrameNanos { }
        handoff.settle()
    }
    LaunchedEffect(handoff.dropped) {
        if (handoff.dropped == 0) return@LaunchedEffect
        withFrameNanos { }
        runCatching { starship.requestFocus() }
    }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(start = FsTheme.spacing.md)
            .onFocusChanged { handoff.onFocusChanged(it.hasFocus) },
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        when (art) {
            is StarshipArt.Building -> BuildingStatus(
                messageRes = R.string.settings_app_icon_getting,
                progress = art.progress,
                onCancel = { onIntent(SettingsIntent.CancelThemeArt) },
                cancelFocus = action,
            )
            is StarshipArt.Failed -> StatusBanner(
                tone = StatusTone.Error,
                message = stringResource(
                    if (art.reason == ThemeArtFailure.NO_GAME_FILES) R.string.settings_app_icon_not_found else R.string.settings_app_icon_not_saved,
                ),
                action = { RetryButton(onClick = onStarship) },
            )
            StarshipArt.NoShip -> StatusBanner(tone = StatusTone.Info, message = stringResource(R.string.settings_app_icon_no_ship))
            StarshipArt.NeedsGameFiles -> {
                DetailLine(
                    stringResource(
                        if (icon.pinned) R.string.settings_app_icon_starship_files_gone else R.string.settings_theme_needs_game_files,
                    ),
                )
                FsButton(
                    text = stringResource(R.string.settings_app_icon_set_up),
                    onClick = onGoToGameFiles,
                    style = FsButtonStyle.Secondary,
                )
            }
            StarshipArt.Checking, StarshipArt.NotBuilt, is StarshipArt.Ready -> if (unsupported) {
                DetailLine(stringResource(R.string.settings_app_icon_unsupported))
                FsButton(
                    text = stringResource(R.string.settings_app_icon_save),
                    onClick = { onIntent(SettingsIntent.SaveStarshipPicture) },
                    style = FsButtonStyle.Secondary,
                )
            } else if (art != StarshipArt.Checking) {
                DetailLine(stringResource(detailRes(icon)))
            }
        }
        icon.notice?.let { notice ->
            StatusBanner(
                tone = if (notice.error) StatusTone.Error else StatusTone.Info,
                message = stringResource(notice.messageRes),
                action = if (notice == AppIconNotice.PinFailed) ({ RetryButton(onClick = onStarship) }) else null,
            )
        }
    }
}

@StringRes
private fun detailRes(icon: AppIconStatus): Int = when {
    icon.confirming == PinConfirm.TopScreen -> R.string.settings_app_icon_confirm_top
    icon.confirming == PinConfirm.Here -> R.string.settings_app_icon_confirm
    icon.pinned -> R.string.settings_app_icon_starship_redraw
    else -> R.string.settings_app_icon_starship_description
}

@Composable
private fun DetailLine(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = modifier
            .padding(end = FsTheme.spacing.md)
            .semantics { liveRegion = LiveRegionMode.Polite },
    )
}

@Composable
private fun RetryButton(onClick: () -> Unit, modifier: Modifier = Modifier) {
    FsButton(
        text = stringResource(R.string.settings_theme_art_retry),
        onClick = onClick,
        style = FsButtonStyle.Secondary,
        modifier = modifier,
    )
}

@Composable
private fun AppIconRowsPreview(state: SettingsUiState) {
    FsTheme {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            AppIconRows(state = state, onIntent = {}, onGoToGameFiles = {}, gamepad = true, onBottomScreen = false)
        }
    }
}

private const val PREVIEW_SHIP = "ship.png"

@FsPreviews
@Composable
private fun AppIconRowsNeedsFilesPreview() {
    AppIconRowsPreview(SettingsUiState(files = previewGameFiles().copy(gameFiles = GameFolder(present = false, path = "extracted"))))
}

@FsPreviews
@Composable
private fun AppIconRowsBuildingPreview() {
    AppIconRowsPreview(SettingsUiState(files = previewGameFiles(), themeArt = ThemeArtState.Building(PREVIEW_ART_PROGRESS)))
}

@FsPreviews
@Composable
private fun AppIconRowsPinnedPreview() {
    AppIconRowsPreview(
        SettingsUiState(
            files = previewGameFiles(),
            themeArt = ThemeArtState.Ready(ThemeArt(ship = PREVIEW_SHIP), partial = true),
            appIcon = AppIconStatus(pinned = true, notice = AppIconNotice.PlanetHelp),
        ),
    )
}

@FsPreviews
@Composable
private fun AppIconRowsUnsupportedPreview() {
    AppIconRowsPreview(
        SettingsUiState(
            files = previewGameFiles(),
            themeArt = ThemeArtState.Ready(ThemeArt(ship = PREVIEW_SHIP), partial = true),
            appIcon = AppIconStatus(supported = false, notice = AppIconNotice.Saved),
        ),
    )
}
