package jr.brian.faceship.home

import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.failureReasonText
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val MODS_DIR = "files/sb4-recomp/mods"

/** Where the player puts [dir] of the app's files, as a file manager shows it. */
@Composable
fun appFolder(dir: String): String = "Android/data/${LocalContext.current.packageName}/$dir"

@Composable
fun modsFolder(): String = appFolder(MODS_DIR)

/** The current [message], whose first action takes focus when it shows. */
@Composable
fun MessageBanner(
    message: HomeMessage,
    onIntent: (ModsIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    val dismiss = { onIntent(ModsIntent.DismissMessage) }
    when (message) {
        is HomeMessage.Installed -> MessageBannerContent(
            tone = StatusTone.Info,
            title = stringResource(R.string.mods_installed_title),
            text = installedText(message.mods),
            primary = stringResource(R.string.mods_installed_turn_on) to { onIntent(ModsIntent.TurnOnInstalled) },
            secondary = stringResource(R.string.mods_installed_not_now) to dismiss,
            modifier = modifier,
        )
        is HomeMessage.ImportFailed -> ErrorBanner(stringResource(R.string.mods_import_failed, failureReasonText(message.reason)), dismiss, modifier)
        HomeMessage.ImportEmpty -> ErrorBanner(stringResource(R.string.mods_import_empty), dismiss, modifier)
        is HomeMessage.SaveFailed -> ErrorBanner(stringResource(R.string.mods_save_failed, failureReasonText(message.reason)), dismiss, modifier)
        is HomeMessage.LoadoutMissing -> MessageBannerContent(
            tone = StatusTone.Info,
            title = null,
            text = loadoutMissingText(message.mods),
            primary = stringResource(R.string.action_ok) to dismiss,
            secondary = null,
            modifier = modifier,
        )
        is HomeMessage.GameImported -> MessageBannerContent(
            tone = StatusTone.Info,
            title = stringResource(R.string.bundle_home_imported_title),
            text = gameImportedText(message),
            primary = stringResource(R.string.action_ok) to dismiss,
            secondary = null,
            modifier = modifier,
            takeFocus = false,
        )
        is HomeMessage.LoadFailed -> MessageBannerContent(
            tone = StatusTone.Error,
            title = null,
            text = stringResource(R.string.mods_load_failed, failureReasonText(message.reason)),
            primary = stringResource(R.string.action_try_again) to { onIntent(ModsIntent.Refresh) },
            secondary = stringResource(R.string.action_ok) to dismiss,
            modifier = modifier,
        )
    }
}

/** Which of a loadout's mods were skipped as no longer installed; also shown on the deck. */
@Composable
fun loadoutMissingText(mods: List<String>): String =
    if (mods.size == 1) {
        stringResource(R.string.loadout_missing_one, mods.first())
    } else {
        pluralStringResource(R.plurals.loadout_missing_many, mods.size, mods.size)
    }

/** Focus stays on Play, so the next press starts the game. */
@Composable
private fun gameImportedText(message: HomeMessage.GameImported): String {
    val size = Formatter.formatShortFileSize(LocalContext.current, message.bytes)
    val files = pluralStringResource(R.plurals.bundle_home_imported, message.files, message.files, size)
    return if (message.hdPack) stringResource(R.string.bundle_home_imported_hd, files) else files
}

@Composable
private fun installedText(mods: List<String>): String =
    if (mods.size == 1) {
        stringResource(R.string.mods_installed_one, mods.first())
    } else {
        pluralStringResource(R.plurals.mods_installed_many, mods.size, mods.size)
    }

/**
 * Offers the Galaxy theme once setup is done: Try it picks it, No thanks keeps the current theme;
 * either way it doesn't come back. It leaves focus on Play, so it never gets in the way.
 */
@Composable
fun GalaxyTryItBanner(onTry: () -> Unit, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    MessageBannerContent(
        tone = StatusTone.Info,
        title = stringResource(R.string.galaxy_banner_title),
        text = stringResource(R.string.galaxy_banner_message),
        primary = stringResource(R.string.galaxy_banner_try) to onTry,
        secondary = stringResource(R.string.galaxy_banner_dismiss) to onDismiss,
        modifier = modifier,
        takeFocus = false,
    )
}

@Composable
private fun ErrorBanner(text: String, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    MessageBannerContent(
        tone = StatusTone.Error,
        title = null,
        text = text,
        primary = stringResource(R.string.action_ok) to onDismiss,
        secondary = null,
        modifier = modifier,
    )
}

@Composable
private fun MessageBannerContent(
    tone: StatusTone,
    title: String?,
    text: String,
    primary: Pair<String, () -> Unit>,
    secondary: Pair<String, () -> Unit>?,
    modifier: Modifier = Modifier,
    takeFocus: Boolean = true,
) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (takeFocus) focus.requestFocus() }
    StatusBanner(
        tone = tone,
        title = title,
        message = text,
        modifier = modifier,
        action = {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
                verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            ) {
                FsButton(
                    text = primary.first,
                    onClick = primary.second,
                    modifier = Modifier.focusRequester(focus),
                )
                if (secondary != null) {
                    FsButton(
                        text = secondary.first,
                        onClick = secondary.second,
                        style = FsButtonStyle.Secondary,
                    )
                }
            }
        },
    )
}

@FsPreviews
@Composable
private fun HomeBannersPreview() {
    FsTheme {
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            MessageBanner(message = HomeMessage.Installed(listOf(stringResource(R.string.preview_mod_name))), onIntent = {})
            MessageBanner(message = HomeMessage.ImportFailed(stringResource(R.string.preview_mod_error)), onIntent = {})
            GalaxyTryItBanner(onTry = {}, onDismiss = {})
        }
    }
}
