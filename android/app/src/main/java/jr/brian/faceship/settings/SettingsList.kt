package jr.brian.faceship.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.drivers.ActiveDriver
import jr.brian.faceship.drivers.DriverPackageProblem
import jr.brian.faceship.drivers.DriverStartupCrash
import jr.brian.faceship.drivers.DriverStoreState
import jr.brian.faceship.drivers.StartupCrashKind
import jr.brian.faceship.drivers.StoredDriver
import jr.brian.faceship.drivers.SystemGpu
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.components.FsSwitchRow
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.launch

/**
 * The settings, a titled card per section. Rows take gamepad focus on the top screen and taps on
 * the deck; [firstRow] is where the top screen puts focus first and [screenSwitch] is the "Use
 * the second screen" row, which reports its focus to [onScreenSwitchFocus]. Showing it looks at
 * the game's files again. Open source licenses opens in its place, on this screen only.
 * [onBottomScreen] is the deck on the second display, where the launcher's confirmations don't show.
 */
@Composable
fun SettingsList(
    state: SettingsUiState,
    onIntent: (SettingsIntent) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(),
    firstRow: FocusRequester? = null,
    screenSwitch: FocusRequester? = null,
    onScreenSwitchFocus: (Boolean) -> Unit = {},
    onBottomScreen: Boolean = false,
) {
    LaunchedEffect(Unit) { onIntent(SettingsIntent.Refresh) }
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    var licensesOpen by rememberSaveable { mutableStateOf(false) }
    var licensesClosed by remember { mutableStateOf(false) }
    if (licensesOpen) {
        LicensesPane(
            onClose = {
                licensesOpen = false
                licensesClosed = true
            },
            modifier = modifier,
            contentPadding = contentPadding,
        )
        return
    }
    Column(
        modifier = modifier
            .verticalScroll(scroll)
            .padding(contentPadding),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xl),
    ) {
        GameFilesSection(state = state, onIntent = onIntent, firstRow = firstRow)
        if (state.showsScreensSection) {
            ScreensSection(
                state = state,
                onIntent = onIntent,
                switchRow = screenSwitch,
                onSwitchFocus = onScreenSwitchFocus,
            )
        }
        InGameSection(state = state, onIntent = onIntent)
        TouchControlsSection(state = state, onIntent = onIntent)
        state.files?.let { files ->
            state.drivers?.let { drivers -> DriverSection(files = files, drivers = drivers, driverImport = state.driverImport, onIntent = onIntent) }
            HdPackSection(pack = files.hdPack, onIntent = onIntent)
            CrashReportsSection(
                reports = files.crashReports,
                confirmDelete = state.confirmDelete,
                notice = state.notice,
                onIntent = onIntent,
            )
        }
        SettingsSection(title = stringResource(R.string.settings_section_appearance)) {
            ThemeRows(state = state, onIntent = onIntent)
            FsSwitchRow(
                title = stringResource(R.string.settings_animate_stars_title),
                description = stringResource(
                    if (FsTheme.motion.reduced) R.string.settings_animate_stars_reduced else R.string.settings_animate_stars_description,
                ),
                checked = state.animateStars,
                onCheckedChange = { onIntent(SettingsIntent.SetAnimateStars(it)) },
            )
            ShipSizeRows(current = state.shipSize, onIntent = onIntent)
            FsFocusRow(onClick = { onIntent(SettingsIntent.ResetShipPosition) }) {
                FsRowText(
                    title = stringResource(R.string.settings_reset_ship_title),
                    description = stringResource(R.string.settings_reset_ship_description),
                )
            }
            AppIconRows(
                state = state,
                onIntent = onIntent,
                onGoToGameFiles = {
                    scope.launch { scroll.animateScrollTo(0) }
                    firstRow?.let { runCatching { it.requestFocus() } }
                },
                gamepad = firstRow != null,
                onBottomScreen = onBottomScreen,
            )
        }
        AboutSection(onOpenLicenses = { licensesOpen = true }, refocus = licensesClosed)
    }
}

private const val PREVIEW_PATH = "Android/data/jr.brian.faceship/files"
private const val PREVIEW_DRIVER = "Mesa Turnip 25.1.0"
private const val PREVIEW_DRIVER_VERSION = "25.1.0"
private const val PREVIEW_PACKAGE_VERSION = "1"
private const val PREVIEW_REPORT = "crash-20261221-101500.txt"
private const val PREVIEW_REPORT_OLDER = "crash-20261220-213000.txt"
private const val PREVIEW_MILLIS = 1_766_311_500_000L
private const val PREVIEW_DAY_MILLIS = 86_400_000L

private fun previewFiles(installed: Boolean) = GameDataStatus(
    gameFiles = GameFolder(present = installed, path = "$PREVIEW_PATH/extracted"),
    driver = if (installed) {
        DriverPackageStatus.Installed(PREVIEW_DRIVER, PREVIEW_DRIVER_VERSION, PREVIEW_PACKAGE_VERSION)
    } else {
        DriverPackageStatus.None
    },
    driverPath = "$PREVIEW_PATH/driver",
    hdPack = HdPackStatus(present = installed, path = "$PREVIEW_PATH/hd/pack", sizeBytes = 3_400_000_000L),
    crashReports = if (installed) {
        listOf(
            CrashReportFile(PREVIEW_REPORT, PREVIEW_MILLIS, 18_000L),
            CrashReportFile(PREVIEW_REPORT_OLDER, PREVIEW_MILLIS - PREVIEW_DAY_MILLIS, 9_500L),
        )
    } else {
        emptyList()
    },
)

private val previewDriver = StoredDriver(
    id = "mesa-turnip-25-1-0",
    name = PREVIEW_DRIVER,
    libraryName = "libvulkan_freedreno.so",
    driverVersion = PREVIEW_DRIVER_VERSION,
    packageVersion = PREVIEW_PACKAGE_VERSION,
    sha256 = "",
    importedAtMillis = PREVIEW_MILLIS,
)

/** The store's driver chosen, its last start crashed when [crashed]. */
private fun previewDrivers(crashed: Boolean) = DriverStoreState(
    drivers = listOf(previewDriver),
    active = ActiveDriver.Custom(previewDriver),
    crash = if (crashed) DriverStartupCrash(previewDriver.id, PREVIEW_MILLIS, StartupCrashKind.NativeCrash) else null,
    systemGpu = SystemGpu(vendor = "Qualcomm", renderer = "Adreno (TM) 740"),
)

@FsPreviews
@Composable
private fun SettingsListPreview() {
    FsTheme {
        SettingsList(
            state = SettingsUiState(
                animateStars = true,
                hasSecondScreen = true,
                hasCutout = true,
                files = previewFiles(installed = true),
                drivers = previewDrivers(crashed = true),
                confirmDelete = PREVIEW_REPORT_OLDER,
            ),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun SettingsListEmptyPreview() {
    FsTheme(reducedMotion = true) {
        SettingsList(
            state = SettingsUiState(
                animateStars = false,
                useSecondScreen = false,
                hasCutout = true,
                avoidCutout = false,
                showPauseButton = false,
                files = previewFiles(installed = false),
                drivers = DriverStoreState(),
                driverImport = DriverImport.Failed(DriverPackageProblem.NoMeta),
                notice = SettingsNotice.DeleteFailed,
            ),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun SettingsListCheckingPreview() {
    FsTheme {
        SettingsList(
            state = SettingsUiState(),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}
