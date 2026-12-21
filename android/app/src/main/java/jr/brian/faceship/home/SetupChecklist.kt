package jr.brian.faceship.home

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.game.UnusableReason
import jr.brian.faceship.settings.DriverPackageStatus
import jr.brian.faceship.settings.GameFolder
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Game files or game library missing: how to copy the game files over (or, with them in place,
 * what the library is), the game files, game library, HD pack and driver package with where each
 * goes and whether it is there, and Check again (where focus starts). [libraryAction] goes under
 * the game library item ([GameLibraryAction]: import and remove); [gameFilesAction] under the
 * game files item while they are missing ([DiscExtractAction]: extract a disc image).
 * [bundleAction] ([GameBundleAction], which brings both) comes first, as the one main action,
 * and then takes [checkAgainModifier] (where focus starts) for its own button.
 */
@Composable
fun SetupChecklist(
    setup: GameSetup,
    onCheckAgain: () -> Unit,
    modifier: Modifier = Modifier,
    checkAgainModifier: Modifier = Modifier,
    libraryAction: (@Composable () -> Unit)? = null,
    gameFilesAction: (@Composable () -> Unit)? = null,
    bundleAction: (@Composable (primaryModifier: Modifier) -> Unit)? = null,
) {
    val filesMissing = !setup.gameFiles.present
    StatusBanner(
        tone = StatusTone.Warning,
        title = stringResource(if (filesMissing) R.string.home_setup_title else R.string.home_setup_library_title),
        message = stringResource(if (filesMissing) R.string.home_setup_message else R.string.home_setup_library_message),
        modifier = modifier,
        action = {
            Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md)) {
                bundleAction?.invoke(checkAgainModifier)
                ChecklistItem(
                    title = stringResource(R.string.setup_game_files),
                    status = stringResource(if (setup.gameFiles.present) R.string.setup_found else R.string.setup_missing),
                    statusColor = if (setup.gameFiles.present) FsTheme.colors.success else FsTheme.colors.warning,
                    detail = setup.gameFiles.path,
                )
                if (filesMissing) gameFilesAction?.invoke()
                LibraryItem(library = setup.library)
                libraryAction?.invoke()
                ChecklistItem(
                    title = stringResource(R.string.setup_hd_pack),
                    status = stringResource(if (setup.hdPack.present) R.string.setup_found else R.string.setup_not_added),
                    statusColor = if (setup.hdPack.present) FsTheme.colors.success else FsTheme.colors.textSecondary,
                    detail = setup.hdPack.path,
                )
                DriverItem(driver = setup.driver, path = setup.driverPath)
                FsButton(
                    text = stringResource(R.string.home_setup_check),
                    onClick = onCheckAgain,
                    style = FsButtonStyle.Secondary,
                    modifier = if (bundleAction == null) checkAgainModifier else Modifier,
                )
            }
        },
    )
}

@Composable
private fun DriverItem(driver: DriverPackageStatus, path: String) {
    val (status, color) = when (driver) {
        is DriverPackageStatus.Installed -> driver.name to FsTheme.colors.success
        DriverPackageStatus.None -> stringResource(R.string.setup_not_added) to FsTheme.colors.textSecondary
        DriverPackageStatus.Unreadable -> stringResource(R.string.setup_unreadable) to FsTheme.colors.warning
    }
    ChecklistItem(title = stringResource(R.string.setup_driver), status = status, statusColor = color, detail = path)
}

/** The library is never a folder the player opens, so its second line says what is wrong instead. */
@Composable
private fun LibraryItem(library: LibrarySetup) {
    val (status, color) = when (library) {
        is LibrarySetup.Ready -> stringResource(
            if (library.bundled) R.string.setup_library_bundled else R.string.setup_found,
        ) to FsTheme.colors.success
        LibrarySetup.Missing -> stringResource(R.string.setup_missing) to FsTheme.colors.warning
        is LibrarySetup.Unusable -> stringResource(R.string.setup_unusable) to FsTheme.colors.warning
    }
    val detail = when (library) {
        is LibrarySetup.Ready -> ""
        LibrarySetup.Missing -> stringResource(R.string.setup_library_missing_detail)
        is LibrarySetup.Unusable -> stringResource(library.reason.detailRes)
    }
    ChecklistItem(title = stringResource(R.string.setup_game_library), status = status, statusColor = color, detail = detail)
}

internal val UnusableReason.detailRes: Int
    get() = when (this) {
        UnusableReason.NotReadable -> R.string.setup_library_not_readable
        UnusableReason.NotElf -> R.string.setup_library_not_elf
        UnusableReason.Not64Bit -> R.string.setup_library_not_64_bit
        UnusableReason.WrongArchitecture -> R.string.setup_library_wrong_architecture
        UnusableReason.NoSdlMain -> R.string.setup_library_no_sdl_main
        UnusableReason.LinkFailed -> R.string.setup_library_link_failed
        UnusableReason.Mismatch -> R.string.setup_library_mismatch
    }

/** The status is a word, so it never relies on color alone. */
@Composable
private fun ChecklistItem(title: String, status: String, statusColor: Color, detail: String) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
            Text(text = title, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
            Text(text = status, style = FsTheme.typography.body, color = statusColor)
        }
        if (detail.isNotEmpty()) {
            Text(text = detail, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary)
        }
    }
}

@Composable
internal fun previewSetup(): GameSetup {
    val path = stringResource(R.string.preview_setup_path)
    return GameSetup(
        gameFiles = GameFolder(present = false, path = path),
        library = LibrarySetup.Missing,
        hdPack = GameFolder(present = false, path = path),
        driverPath = path,
    )
}

@FsPreviews
@Composable
private fun SetupChecklistPreview() {
    FsTheme {
        SetupChecklist(
            setup = previewSetup(),
            onCheckAgain = {},
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun SetupChecklistLibraryPreview() {
    FsTheme {
        SetupChecklist(
            setup = previewSetup().copy(
                gameFiles = GameFolder(present = true, path = stringResource(R.string.preview_setup_path)),
                library = LibrarySetup.Unusable(UnusableReason.WrongArchitecture),
            ),
            onCheckAgain = {},
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}
