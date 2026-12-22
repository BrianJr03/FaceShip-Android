package jr.brian.faceship.settings

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Intent
import android.text.format.Formatter
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import java.text.DateFormat
import java.util.Date
import jr.brian.faceship.R
import jr.brian.faceship.appicon.DeviceStarshipShortcut
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.flow.Flow

/** The game's crash reports, newest first, each with Share and Delete (pressed twice). */
@Composable
internal fun CrashReportsSection(
    reports: List<CrashReportFile>,
    confirmDelete: String?,
    notice: SettingsNotice?,
    onIntent: (SettingsIntent) -> Unit,
) {
    SettingsSection(title = stringResource(R.string.settings_section_crashes)) {
        if (reports.isEmpty()) {
            FsFocusRow(onClick = { onIntent(SettingsIntent.Refresh) }) {
                FsRowText(
                    title = stringResource(R.string.settings_crashes_none),
                    description = stringResource(R.string.settings_crashes_none_description),
                )
            }
        }
        reports.forEach { report ->
            CrashReportRow(
                report = report,
                confirming = report.name == confirmDelete,
                onShare = { onIntent(SettingsIntent.ShareCrashReport(report.name)) },
                onDelete = { onIntent(SettingsIntent.DeleteCrashReport(report.name)) },
            )
        }
        if (notice != null) {
            Text(
                text = stringResource(notice.messageRes),
                style = FsTheme.typography.label,
                color = FsTheme.colors.danger,
                modifier = Modifier.padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.xs),
            )
        }
    }
}

@Composable
private fun CrashReportRow(report: CrashReportFile, confirming: Boolean, onShare: () -> Unit, onDelete: () -> Unit) {
    val context = LocalContext.current
    val dateFormat = remember { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT) }
    val title = dateFormat.format(Date(report.modifiedMillis))
    val description = stringResource(
        R.string.settings_crash_description,
        report.name,
        Formatter.formatShortFileSize(context, report.sizeBytes),
    )
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.focus.minTarget)
            .padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.xs),
    ) {
        if (maxWidth < CrashRowStackBelow) {
            Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                FsRowText(title = title, description = description)
                Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                    CrashReportButtons(confirming = confirming, onShare = onShare, onDelete = onDelete)
                }
            }
        } else {
            Row(
                horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                FsRowText(title = title, description = description, modifier = Modifier.weight(1f))
                CrashReportButtons(confirming = confirming, onShare = onShare, onDelete = onDelete)
            }
        }
    }
}

/** Narrower than this (the deck beside the showcase), the buttons go under the report's name. */
private val CrashRowStackBelow = 560.dp

@Composable
private fun CrashReportButtons(confirming: Boolean, onShare: () -> Unit, onDelete: () -> Unit) {
    FsButton(
        text = stringResource(R.string.settings_crash_share),
        onClick = onShare,
        style = FsButtonStyle.Secondary,
    )
    FsButton(
        text = stringResource(if (confirming) R.string.settings_crash_confirm_delete else R.string.settings_crash_delete),
        onClick = onDelete,
        style = FsButtonStyle.Secondary,
    )
}

/**
 * Opens the share sheet for each [SettingsEffect.Share], the system Save dialog for the
 * Starship icon's picture and the file picker for a driver zip, whose answers go to [onIntent]. Only the top screen's activity calls
 * this, so a press on either screen opens one sheet or dialog there.
 */
@Composable
fun SettingsEffects(effects: Flow<SettingsEffect>, onIntent: (SettingsIntent) -> Unit) {
    val context = LocalContext.current
    val title = stringResource(R.string.settings_crash_share_title)
    val currentOnIntent by rememberUpdatedState(onIntent)
    val savePicture = rememberLauncherForActivityResult(CreateDocument(DeviceStarshipShortcut.PICTURE_MIME_TYPE)) { uri ->
        currentOnIntent(SettingsIntent.StarshipPictureTarget(uri?.toString()))
    }
    val pickDriverZip = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        currentOnIntent(SettingsIntent.DriverZipPicked(uri?.toString()))
    }
    LaunchedEffect(effects) {
        effects.collect { effect ->
            when (effect) {
                is SettingsEffect.Share -> {
                    val uri = effect.target.uri.toUri()
                    val send = Intent(Intent.ACTION_SEND)
                        .setType(effect.target.mimeType)
                        .putExtra(Intent.EXTRA_STREAM, uri)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    send.clipData = ClipData.newRawUri(null, uri)
                    try {
                        context.startActivity(Intent.createChooser(send, title))
                    } catch (e: ActivityNotFoundException) {
                        Log.w(TAG, "no share sheet", e)
                    }
                }
                SettingsEffect.PickStarshipPictureTarget -> try {
                    savePicture.launch(DeviceStarshipShortcut.PICTURE_FILE_NAME)
                } catch (e: ActivityNotFoundException) {
                    Log.w(TAG, "no save dialog", e)
                    currentOnIntent(SettingsIntent.StarshipPictureTarget(null))
                }
                SettingsEffect.PickDriverZip -> try {
                    pickDriverZip.launch(DRIVER_ZIP_TYPES)
                } catch (e: ActivityNotFoundException) {
                    Log.w(TAG, "no file picker", e)
                    currentOnIntent(SettingsIntent.DriverZipPicked(null))
                }
            }
        }
    }
}

private const val TAG = "Settings"

/** Samsung's picker hides a .zip under application/zip alone. */
private val DRIVER_ZIP_TYPES = arrayOf("application/zip", "application/x-zip-compressed", "application/octet-stream")
