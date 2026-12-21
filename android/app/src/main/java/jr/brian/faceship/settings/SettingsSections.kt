package jr.brian.faceship.settings

import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.components.FsSwitchRow
import jr.brian.faceship.ui.theme.FsTheme

/** A titled card of rows. */
@Composable
internal fun SettingsSection(title: String, rows: @Composable ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        Text(
            text = title,
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier
                .padding(start = FsTheme.spacing.xs)
                .semantics { heading() },
        )
        FsCard(content = rows)
    }
}

/**
 * Found or missing, with the folder. Always the same row (checking, failed or the result), so the
 * top screen's first focus stays on it as the files load; A looks again.
 */
@Composable
internal fun GameFilesSection(state: SettingsUiState, onIntent: (SettingsIntent) -> Unit, firstRow: FocusRequester?) {
    val folder = state.files?.gameFiles
    val title = when {
        state.filesFailed && folder == null -> stringResource(R.string.settings_files_failed)
        folder == null -> stringResource(R.string.settings_files_checking)
        folder.present -> stringResource(R.string.settings_game_files_found)
        else -> stringResource(R.string.settings_game_files_missing)
    }
    val description = when {
        folder == null -> null
        folder.present -> folder.path
        else -> stringResource(R.string.settings_game_files_missing_description, folder.path)
    }
    SettingsSection(title = stringResource(R.string.settings_section_game_files)) {
        FsFocusRow(
            onClick = { onIntent(SettingsIntent.Refresh) },
            modifier = if (firstRow != null) Modifier.focusRequester(firstRow) else Modifier,
        ) {
            FsRowText(title = title, description = description)
        }
    }
}

/**
 * "Use the second screen" only on a device with a second display: Off takes the bottom screen
 * down at once and docks the deck beside the showcase. "Avoid camera cutout" only where a display
 * has a camera cutout: the screens follow it at once. The game reads both as it starts.
 */
@Composable
internal fun ScreensSection(
    state: SettingsUiState,
    onIntent: (SettingsIntent) -> Unit,
    switchRow: FocusRequester?,
    onSwitchFocus: (Boolean) -> Unit,
) {
    SettingsSection(title = stringResource(R.string.settings_section_screens)) {
        if (state.hasSecondScreen) {
            FsSwitchRow(
                title = stringResource(R.string.settings_use_second_screen_title),
                description = stringResource(R.string.settings_use_second_screen_description),
                checked = state.useSecondScreen,
                onCheckedChange = { onIntent(SettingsIntent.SetUseSecondScreen(it)) },
                modifier = Modifier
                    .then(if (switchRow != null) Modifier.focusRequester(switchRow) else Modifier)
                    .onFocusChanged { onSwitchFocus(it.hasFocus) },
            )
        }
        if (state.hasCutout) {
            FsSwitchRow(
                title = stringResource(R.string.settings_avoid_cutout_title),
                description = stringResource(R.string.settings_avoid_cutout_description),
                checked = state.avoidCutout,
                onCheckedChange = { onIntent(SettingsIntent.SetAvoidCutout(it)) },
            )
        }
    }
}

/** The system driver, and the package in `driver/` to choose instead when there is one. */
@Composable
internal fun DriverSection(files: GameDataStatus, choice: DriverChoice, onIntent: (SettingsIntent) -> Unit) {
    SettingsSection(title = stringResource(R.string.settings_section_driver)) {
        when (val driver = files.driver) {
            is DriverPackageStatus.Installed -> {
                DriverRow(
                    title = stringResource(R.string.settings_driver_system),
                    description = stringResource(R.string.settings_driver_system_description),
                    inUse = choice == DriverChoice.System,
                    onClick = { onIntent(SettingsIntent.SetDriver(DriverChoice.System)) },
                )
                DriverRow(
                    title = driver.name.ifBlank { stringResource(R.string.settings_driver_package_fallback) },
                    description = packageDescription(driver, files.driverPath),
                    inUse = choice == DriverChoice.Package,
                    onClick = { onIntent(SettingsIntent.SetDriver(DriverChoice.Package)) },
                )
            }
            DriverPackageStatus.None -> FsFocusRow(onClick = { onIntent(SettingsIntent.Refresh) }) {
                FsRowText(
                    title = stringResource(R.string.settings_driver_system),
                    description = stringResource(R.string.settings_driver_none, files.driverPath),
                )
            }
            DriverPackageStatus.Unreadable -> FsFocusRow(onClick = { onIntent(SettingsIntent.Refresh) }) {
                FsRowText(
                    title = stringResource(R.string.settings_driver_unreadable),
                    description = stringResource(R.string.settings_driver_unreadable_description, files.driverPath),
                )
            }
        }
    }
}

@Composable
private fun packageDescription(driver: DriverPackageStatus.Installed, path: String): String {
    val driverVersion = driver.driverVersion
    val packageVersion = driver.packageVersion
    return when {
        driverVersion != null && packageVersion != null ->
            stringResource(R.string.settings_driver_versions, driverVersion, packageVersion)
        driverVersion != null -> stringResource(R.string.settings_driver_version, driverVersion)
        else -> stringResource(R.string.settings_driver_package_location, path)
    }
}

/** One driver to choose: the whole row is the target, "In use" marks the chosen one. */
@Composable
private fun DriverRow(title: String, description: String, inUse: Boolean, onClick: () -> Unit) {
    FsFocusRow(
        onClick = onClick,
        selected = inUse,
        role = Role.RadioButton,
        modifier = Modifier.semantics { selected = inUse },
    ) {
        FsRowText(title = title, description = description, modifier = Modifier.weight(1f))
        if (inUse) {
            Spacer(Modifier.width(FsTheme.spacing.lg))
            Text(
                text = stringResource(R.string.settings_in_use),
                style = FsTheme.typography.label,
                color = FsTheme.colors.accent,
            )
        }
    }
}

/** Whether `hd/pack` is there and how much room it takes; A looks again. */
@Composable
internal fun HdPackSection(pack: HdPackStatus, onIntent: (SettingsIntent) -> Unit) {
    val context = LocalContext.current
    SettingsSection(title = stringResource(R.string.settings_section_hd)) {
        FsFocusRow(onClick = { onIntent(SettingsIntent.Refresh) }) {
            if (pack.present) {
                FsRowText(
                    title = stringResource(R.string.settings_hd_present),
                    description = stringResource(
                        R.string.settings_hd_present_description,
                        Formatter.formatShortFileSize(context, pack.sizeBytes),
                        pack.path,
                    ),
                )
            } else {
                FsRowText(
                    title = stringResource(R.string.settings_hd_missing),
                    description = stringResource(R.string.settings_hd_missing_description, pack.path),
                )
            }
        }
    }
}

/** Open source licenses; [refocus] puts focus back on it after the licenses close. */
@Composable
internal fun AboutSection(onOpenLicenses: () -> Unit, refocus: Boolean) {
    val row = remember { FocusRequester() }
    LaunchedEffect(refocus) { if (refocus) runCatching { row.requestFocus() } }
    SettingsSection(title = stringResource(R.string.settings_section_about)) {
        FsFocusRow(onClick = onOpenLicenses, modifier = Modifier.focusRequester(row)) {
            FsRowText(
                title = stringResource(R.string.settings_licenses_title),
                description = stringResource(R.string.settings_licenses_description),
            )
        }
    }
}
