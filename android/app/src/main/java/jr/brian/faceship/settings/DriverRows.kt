package jr.brian.faceship.settings

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.drivers.ActiveDriver
import jr.brian.faceship.drivers.DriverPackageProblem
import jr.brian.faceship.drivers.DriverStartupCrash
import jr.brian.faceship.drivers.DriverStoreState
import jr.brian.faceship.drivers.SYSTEM_DRIVER
import jr.brian.faceship.drivers.StoredDriver
import jr.brian.faceship.drivers.SystemGpu
import jr.brian.faceship.home.driverCrashReason
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The system driver and one custom driver: the active store driver (else the first one), or the
 * package in `driver/` when the store has none yet, which choosing imports. Import driver last.
 */
@Composable
internal fun DriverSection(
    files: GameDataStatus,
    drivers: DriverStoreState,
    driverImport: DriverImport?,
    onIntent: (SettingsIntent) -> Unit,
) {
    SettingsSection(title = stringResource(R.string.settings_section_driver)) {
        val stored = (drivers.active as? ActiveDriver.Custom)?.driver ?: drivers.drivers.firstOrNull()
        val folderPackage = files.driver as? DriverPackageStatus.Installed
        val warning = systemDriverWarning(drivers.systemGpu)
        when {
            stored != null -> {
                SystemDriverRow(inUse = drivers.inUse == null, warning = warning, onIntent = onIntent)
                DriverRow(
                    title = stored.name,
                    description = storedDescription(stored, crash = drivers.crash?.takeIf { drivers.crashedWith?.id == stored.id }),
                    inUse = drivers.inUse?.id == stored.id,
                    onClick = { onIntent(SettingsIntent.SelectDriver(stored.id)) },
                )
            }
            folderPackage != null -> {
                SystemDriverRow(inUse = true, warning = warning, onIntent = onIntent)
                DriverRow(
                    title = folderPackage.name.ifBlank { stringResource(R.string.settings_driver_package_fallback) },
                    description = versionsDescription(folderPackage.driverVersion, folderPackage.packageVersion)
                        ?: stringResource(R.string.settings_driver_package_location, files.driverPath),
                    inUse = false,
                    onClick = { onIntent(SettingsIntent.UseDriverFolderPackage) },
                )
            }
            files.driver == DriverPackageStatus.Unreadable -> FsFocusRow(onClick = { onIntent(SettingsIntent.Refresh) }) {
                FsRowText(
                    title = stringResource(R.string.settings_driver_unreadable),
                    description = withWarning(warning, stringResource(R.string.settings_driver_unreadable_description, files.driverPath)),
                )
            }
            else -> FsFocusRow(onClick = { onIntent(SettingsIntent.Refresh) }) {
                FsRowText(
                    title = stringResource(R.string.settings_driver_system),
                    description = withWarning(warning, stringResource(R.string.settings_driver_none, files.driverPath)),
                )
            }
        }
        ImportDriverRow(driverImport = driverImport, onIntent = onIntent)
    }
}

/** Opens the file picker for a driver zip; how the last one went shows under it. */
@Composable
private fun ImportDriverRow(driverImport: DriverImport?, onIntent: (SettingsIntent) -> Unit) {
    FsFocusRow(
        onClick = { onIntent(SettingsIntent.ImportDriver) },
        enabled = driverImport != DriverImport.Importing,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        FsRowText(
            title = stringResource(R.string.settings_driver_import),
            description = when (driverImport) {
                null -> stringResource(R.string.settings_driver_import_description)
                DriverImport.Importing -> stringResource(R.string.settings_driver_importing)
                is DriverImport.InUse -> stringResource(R.string.settings_driver_imported, driverImport.name)
                is DriverImport.Failed -> stringResource(importProblemText(driverImport.problem))
            },
        )
    }
}

@StringRes
private fun importProblemText(problem: DriverPackageProblem?): Int = when (problem) {
    null -> R.string.settings_driver_import_cant_read
    DriverPackageProblem.NotAZip -> R.string.settings_driver_import_not_zip
    DriverPackageProblem.NoMeta -> R.string.settings_driver_import_no_meta
    DriverPackageProblem.UnreadableMeta -> R.string.settings_driver_import_bad_meta
    DriverPackageProblem.BadLibraryName -> R.string.settings_driver_import_bad_library_name
    DriverPackageProblem.NoLibrary -> R.string.settings_driver_import_no_library
    DriverPackageProblem.NotArm64Library -> R.string.settings_driver_import_not_arm64
    DriverPackageProblem.TooLarge -> R.string.settings_driver_import_too_large
    DriverPackageProblem.UnsafePath -> R.string.settings_driver_import_unsafe
    DriverPackageProblem.SeveralPackages -> R.string.settings_driver_import_several
}

@Composable
private fun SystemDriverRow(inUse: Boolean, warning: String?, onIntent: (SettingsIntent) -> Unit) {
    DriverRow(
        title = stringResource(R.string.settings_driver_system),
        description = warning ?: stringResource(R.string.settings_driver_system_description),
        inUse = inUse,
        onClick = { onIntent(SettingsIntent.SelectDriver(SYSTEM_DRIVER)) },
    )
}

/** Qualcomm's own driver on an Adreno 7xx loses the GPU in this game (T92); the choice stays the player's. */
@Composable
private fun systemDriverWarning(gpu: SystemGpu?): String? {
    val model = gpu?.adrenoModel?.takeIf { gpu.losesGpuInGame } ?: return null
    return stringResource(R.string.settings_driver_system_loses_gpu, model.toString())
}

private fun withWarning(warning: String?, text: String): String = if (warning == null) text else "$warning $text"

@Composable
private fun storedDescription(driver: StoredDriver, crash: DriverStartupCrash?): String = when {
    crash != null -> stringResource(R.string.settings_driver_crashed, driverCrashReason(crash))
    else -> versionsDescription(driver.driverVersion, driver.packageVersion)
        ?: stringResource(R.string.settings_driver_library, driver.libraryName)
}

@Composable
private fun versionsDescription(driverVersion: String?, packageVersion: String?): String? = when {
    driverVersion != null && packageVersion != null ->
        stringResource(R.string.settings_driver_versions, driverVersion, packageVersion)
    driverVersion != null -> stringResource(R.string.settings_driver_version, driverVersion)
    else -> null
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
