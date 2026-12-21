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
import jr.brian.faceship.settings.DriverPackageStatus
import jr.brian.faceship.settings.GameFolder
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Game files missing: how to copy them over, the game files, HD pack and driver package with
 * where each goes and whether it is there, and Check again (where focus starts).
 */
@Composable
fun SetupChecklist(
    setup: GameSetup,
    onCheckAgain: () -> Unit,
    modifier: Modifier = Modifier,
    checkAgainModifier: Modifier = Modifier,
) {
    StatusBanner(
        tone = StatusTone.Warning,
        title = stringResource(R.string.home_setup_title),
        message = stringResource(R.string.home_setup_message),
        modifier = modifier,
        action = {
            Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md)) {
                ChecklistItem(
                    title = stringResource(R.string.setup_game_files),
                    status = stringResource(if (setup.gameFiles.present) R.string.setup_found else R.string.setup_missing),
                    statusColor = if (setup.gameFiles.present) FsTheme.colors.success else FsTheme.colors.warning,
                    path = setup.gameFiles.path,
                )
                ChecklistItem(
                    title = stringResource(R.string.setup_hd_pack),
                    status = stringResource(if (setup.hdPack.present) R.string.setup_found else R.string.setup_not_added),
                    statusColor = if (setup.hdPack.present) FsTheme.colors.success else FsTheme.colors.textSecondary,
                    path = setup.hdPack.path,
                )
                DriverItem(driver = setup.driver, path = setup.driverPath)
                FsButton(
                    text = stringResource(R.string.home_setup_check),
                    onClick = onCheckAgain,
                    style = FsButtonStyle.Secondary,
                    modifier = checkAgainModifier.bringIntoViewOnFocus(),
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
    ChecklistItem(title = stringResource(R.string.setup_driver), status = status, statusColor = color, path = path)
}

/** The status is a word, so it never relies on color alone. */
@Composable
private fun ChecklistItem(title: String, status: String, statusColor: Color, path: String) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
            Text(text = title, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
            Text(text = status, style = FsTheme.typography.body, color = statusColor)
        }
        if (path.isNotEmpty()) {
            Text(text = path, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary)
        }
    }
}

@Composable
internal fun previewSetup(): GameSetup {
    val path = stringResource(R.string.preview_setup_path)
    return GameSetup(
        gameFiles = GameFolder(present = false, path = path),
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
