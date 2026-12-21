package jr.brian.faceship.browse

import android.text.format.Formatter
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbFile
import jr.brian.faceship.mods.GbFileBlocker
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.failureReasonText
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * One download: name, size, and either why it can't be installed on Android or its install
 * button. The button stays the same control through Install, Cancel and Installing, so focus
 * never drops while an install runs. [install] is this file's status ([InstallStatus.Idle] when
 * another file's); [busy] hides the button while another file installs. With [update], the mod
 * is installed already and Install says Update.
 */
@Composable
fun GbFileRow(
    file: GbFile,
    install: InstallStatus,
    busy: Boolean,
    onIntent: (ModDetailsIntent) -> Unit,
    modifier: Modifier = Modifier,
    buttonFocus: FocusRequester? = null,
    update: Boolean = false,
    notRiivolution: Boolean = false,
) {
    val installs = file.installable && !notRiivolution
    FsCard(modifier = modifier) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
                Text(text = file.name, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
                Text(
                    text = Formatter.formatShortFileSize(LocalContext.current, file.sizeBytes),
                    style = FsTheme.typography.label,
                    color = FsTheme.colors.textSecondary,
                )
                if (file.description.isNotBlank()) {
                    Text(text = file.description, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary)
                }
                if (!file.installable) {
                    Text(text = blockerText(file), style = FsTheme.typography.body, color = FsTheme.colors.warning)
                } else if (notRiivolution) {
                    NotRiivolutionText()
                }
                InstallProgress(install)
            }
            if (installs && (!busy || install.fileId == file.id)) {
                InstallButton(
                    install = install,
                    onIntent = onIntent,
                    fileId = file.id,
                    update = update,
                    modifier = buttonFocus?.let { Modifier.focusRequester(it) } ?: Modifier,
                )
            }
        }
    }
}

@Composable
private fun InstallButton(
    install: InstallStatus,
    onIntent: (ModDetailsIntent) -> Unit,
    fileId: Long,
    update: Boolean,
    modifier: Modifier = Modifier,
) {
    val (text, intent) = when (install) {
        is InstallStatus.Downloading -> R.string.details_cancel to ModDetailsIntent.CancelInstall
        is InstallStatus.Installing -> R.string.details_installing to null
        is InstallStatus.Installed -> installLabel(installed = true, update) to null
        else -> installLabel(installed = false, update) to ModDetailsIntent.Install(fileId)
    }
    FsButton(
        text = stringResource(text),
        onClick = { intent?.let(onIntent) },
        style = if (install is InstallStatus.Downloading) FsButtonStyle.Secondary else FsButtonStyle.Primary,
        modifier = modifier,
    )
}

/** Install's label: Installed once [installed] here, else Update when the mod is there already ([update]). */
@StringRes
internal fun installLabel(installed: Boolean, update: Boolean): Int = when {
    installed -> R.string.details_installed_short
    update -> R.string.details_update
    else -> R.string.details_install
}

/** Progress while downloading or installing, else how the last try ended. */
@Composable
internal fun InstallProgress(install: InstallStatus) {
    val context = LocalContext.current
    val colors = FsTheme.colors
    when (install) {
        is InstallStatus.Downloading -> {
            LinearProgressIndicator(
                progress = { install.progress },
                color = colors.accent,
                trackColor = colors.surfaceHigh,
                modifier = Modifier.fillMaxWidth().padding(top = FsTheme.spacing.xs),
            )
            Text(
                text = stringResource(
                    R.string.details_downloading,
                    Formatter.formatShortFileSize(context, install.doneBytes),
                    Formatter.formatShortFileSize(context, install.totalBytes),
                ),
                style = FsTheme.typography.label,
                color = colors.textSecondary,
            )
        }
        is InstallStatus.Installing -> LinearProgressIndicator(
            color = colors.accent,
            trackColor = colors.surfaceHigh,
            modifier = Modifier.fillMaxWidth().padding(top = FsTheme.spacing.xs),
        )
        is InstallStatus.Canceled ->
            Text(text = stringResource(R.string.details_canceled), style = FsTheme.typography.body, color = colors.textSecondary)
        is InstallStatus.NoMods ->
            Text(text = stringResource(R.string.mods_import_empty), style = FsTheme.typography.body, color = colors.danger)
        is InstallStatus.Failed -> Text(
            text = when (val problem = install.problem) {
                BrowseProblem.Offline -> stringResource(R.string.details_install_offline)
                is BrowseProblem.Error -> stringResource(R.string.details_install_failed, failureReasonText(problem.reason))
            },
            style = FsTheme.typography.body,
            color = colors.danger,
        )
        is InstallStatus.Installed, InstallStatus.Idle -> Unit
    }
}

/** A string resource and its one argument, if it takes one. */
data class TextRes(@param:StringRes val res: Int, val arg: String? = null)

/** Why [file] can't be installed on Android, in plain words. */
fun blockerOf(file: GbFile): TextRes = when (file.blocker) {
    GbFileBlocker.EMPTY -> TextRes(R.string.blocker_empty)
    GbFileBlocker.ARCHIVED -> TextRes(R.string.blocker_archived)
    GbFileBlocker.NOT_CLEAN -> TextRes(R.string.blocker_not_clean)
    GbFileBlocker.NO_MD5 -> TextRes(R.string.blocker_no_md5)
    GbFileBlocker.NOT_ARCHIVE -> TextRes(R.string.blocker_not_archive)
    null -> TextRes(R.string.blocker_unknown)
}

@Composable
fun blockerText(file: GbFile): String = blockerOf(file).let { text ->
    text.arg?.let { stringResource(text.res, it) } ?: stringResource(text.res)
}

internal fun previewFile(id: Long, name: String, format: GbArchiveFormat, blocker: GbFileBlocker? = null) = GbFile(
    id = id,
    name = name,
    sizeBytes = 4_200_000,
    md5 = "",
    format = format,
    description = "",
    downloads = 0,
    installable = blocker == null,
    blocker = blocker,
)

@FsPreviews
@Composable
private fun GbFileRowPreview() {
    FsTheme {
        val zip = previewFile(1, stringResource(R.string.preview_gb_file_zip), GbArchiveFormat.ZIP)
        Column(
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        ) {
            GbFileRow(file = zip, install = InstallStatus.Idle, busy = false, onIntent = {})
            GbFileRow(
                file = zip,
                install = InstallStatus.Downloading(zip.id, 1_500_000, zip.sizeBytes),
                busy = true,
                onIntent = {},
            )
            GbFileRow(file = zip, install = InstallStatus.Idle, busy = false, onIntent = {}, notRiivolution = true)
            GbFileRow(
                file = previewFile(2, stringResource(R.string.preview_gb_file_archived), GbArchiveFormat.ZIP, GbFileBlocker.ARCHIVED),
                install = InstallStatus.Idle,
                busy = false,
                onIntent = {},
            )
        }
    }
}
