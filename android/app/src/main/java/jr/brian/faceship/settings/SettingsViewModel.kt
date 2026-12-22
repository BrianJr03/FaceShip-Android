package jr.brian.faceship.settings

import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.R
import jr.brian.faceship.appicon.AppIconController
import jr.brian.faceship.appicon.AppIconStatus
import jr.brian.faceship.appicon.StarshipArt
import jr.brian.faceship.appicon.StarshipShortcut
import jr.brian.faceship.appicon.starshipArt
import jr.brian.faceship.drivers.DriverStoreRepository
import jr.brian.faceship.drivers.DriverStoreState
import jr.brian.faceship.themeart.ThemeArtRepository
import jr.brian.faceship.themeart.ThemeArtState
import jr.brian.faceship.touch.TouchControlsMode
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A line under the crash reports when an action on one failed. */
enum class SettingsNotice(@param:StringRes val messageRes: Int) {
    ShareFailed(R.string.settings_crash_share_failed),
    DeleteFailed(R.string.settings_crash_delete_failed),
}

@Immutable
data class SettingsUiState(
    val animateStars: Boolean = AppSettings().animateStars,
    val shipPosition: ShipPosition? = AppSettings().shipPosition,
    val shipSize: ShipSize = AppSettings().shipSize,
    /** The driver store and the choice in force; null until first looked at. */
    val drivers: DriverStoreState? = null,
    /** The last driver zip picked in Settings; null when none was this session. */
    val driverImport: DriverImport? = null,
    val useSecondScreen: Boolean = AppSettings().useSecondScreen,
    val theme: ThemeChoice = AppSettings().theme,
    /** The device has a second display right now; "Use the second screen" shows only then. */
    val hasSecondScreen: Boolean = false,
    val avoidCutout: Boolean = AppSettings().avoidCutout,
    /** A display of the device has a camera cutout; "Avoid camera cutout" shows only then. */
    val hasCutout: Boolean = false,
    val showPauseButton: Boolean = AppSettings().showPauseButton,
    /** Null until the files were first looked at. */
    val files: GameDataStatus? = null,
    val filesFailed: Boolean = false,
    /** The crash report whose Delete was pressed once; a second press deletes it. */
    val confirmDelete: String? = null,
    val notice: SettingsNotice? = null,
    /**
     * "Use the second screen" was just flipped, so the layout is about to change under it: the
     * next top-screen Settings starts its focus on that switch instead of the first row. Only that
     * showcase spends it, not the one it replaces going away.
     */
    val refocusScreenSwitch: Boolean = false,
    /** The saved settings were read; until then the values above are defaults. */
    val loaded: Boolean = false,
    /** The Galaxy theme's pictures: none, building, ready or why the last build stopped. */
    val themeArt: ThemeArtState = ThemeArtState.None,
    val useGameArt: Boolean = AppSettings().useGameArt,
    val starPointer: Boolean = AppSettings().starPointer,
    val galaxyBannerDismissed: Boolean = AppSettings().galaxyBannerDismissed,
    /** Clear theme art was pressed once: the bytes it would free. A second press clears. */
    val confirmClearArt: Long? = null,
    /** Goes up each time a build the player watched ends with art; each new one is announced once. */
    val themeArtReadyCount: Int = 0,
    val touchControls: TouchControlsMode = AppSettings().touchControls,
    val touchOpacity: Float = AppSettings().touchOpacity,
    /** The app icon: whether the Starship shortcut is on the home screen, and what a press did. */
    val appIcon: AppIconStatus = AppIconStatus(),
) {
    /** Where the Starship icon's picture stands. */
    val starshipArt: StarshipArt get() = starshipArt(files, themeArt)

    /** The game's files were found the last time they were looked at. */
    val gameFilesPresent: Boolean get() = files?.gameFiles?.present == true

    /** [theme] can be picked now; one that needs the game's files waits for them. */
    fun canChoose(theme: ThemeChoice): Boolean = !theme.needsGameFiles || gameFilesPresent

    /** The Galaxy theme's art rows (rebuild, clear, "Use game art") show under it. */
    val showsThemeArtRows: Boolean get() = theme == ThemeChoice.Galaxy || themeArt is ThemeArtState.Ready

    /** The Screens section shows when it has a row: a second display or a camera cutout. */
    val showsScreensSection: Boolean get() = hasSecondScreen || hasCutout

    /** "Star Pointer on focus" shows only while Galaxy, the one theme with the pointer, is in use. */
    val showsStarPointerRow: Boolean get() = theme == ThemeChoice.Galaxy

    /** The home screen may offer the Galaxy theme, once its setup is complete. */
    val offersGalaxy: Boolean get() = loaded && theme != ThemeChoice.Galaxy && !galaxyBannerDismissed

    /** Where a top-screen Settings that appears now puts gamepad focus first. */
    val startFocus: SettingsStartFocus
        get() = if (refocusScreenSwitch && hasSecondScreen) SettingsStartFocus.ScreenSwitch else SettingsStartFocus.FirstRow
}

enum class SettingsStartFocus { FirstRow, ScreenSwitch }

sealed interface SettingsIntent {
    data class SetAnimateStars(val on: Boolean) : SettingsIntent

    /** The ship let go at [x], [y] (shares of its room); off-screen values are clamped. */
    data class MoveShip(val x: Float, val y: Float) : SettingsIntent

    data object ResetShipPosition : SettingsIntent

    data class SetShipSize(val size: ShipSize) : SettingsIntent

    /** Looks at the game's files again (the player may have copied some in). */
    data object Refresh : SettingsIntent

    /**
     * Home is back (from the game, say): looks again even with a look under way, and again
     * shortly while the last driver start isn't settled, so a crash shows without a visit.
     */
    data object Resumed : SettingsIntent

    /** `system` or a store id; also clears the startup crash record. */
    data class SelectDriver(val key: String) : SettingsIntent

    /** Imports the package in the external `driver/` folder into the store and selects it. */
    data object UseDriverFolderPackage : SettingsIntent

    /** Opens the system file picker for an AdrenoTools driver zip. */
    data object ImportDriver : SettingsIntent

    /** The zip picked for Import driver, or null when the picker was canceled. */
    data class DriverZipPicked(val uri: String?) : SettingsIntent

    data class SetUseSecondScreen(val on: Boolean) : SettingsIntent

    /** Applies the theme at once; Galaxy also builds its art when there is none yet. */
    data class SetTheme(val choice: ThemeChoice) : SettingsIntent

    /** Builds the Galaxy theme's art again (Rebuild, or Retry after a failure). */
    data object BuildThemeArt : SettingsIntent

    /** Stops the art build; the art from before (or none) stays. */
    data object CancelThemeArt : SettingsIntent

    /** The first press asks to confirm, with the room it frees; the second deletes the art. */
    data object ClearThemeArt : SettingsIntent

    data class SetUseGameArt(val on: Boolean) : SettingsIntent

    data class SetStarPointer(val on: Boolean) : SettingsIntent

    /** The home screen's banner: picks Galaxy, and the banner doesn't come back. */
    data object TryGalaxy : SettingsIntent

    /** The home screen's banner was dismissed for good. */
    data object DismissGalaxyBanner : SettingsIntent

    /**
     * The top-screen Settings that started with [SettingsUiState.refocusScreenSwitch] put focus
     * on the switch (or gave up), so it is spent.
     */
    data object ScreenSwitchRefocusDone : SettingsIntent

    /** From the home screen as displays come and go: whether a second display is there. */
    data class SecondScreenPresent(val present: Boolean) : SettingsIntent

    /** Applies to the screens at once; the game reads it as it starts. */
    data class SetAvoidCutout(val on: Boolean) : SettingsIntent

    /** The game reads it as it starts. */
    data class SetShowPauseButton(val show: Boolean) : SettingsIntent

    /** From the home screen as it starts: whether any display has a camera cutout. */
    data class CutoutPresent(val present: Boolean) : SettingsIntent

    /** The game reads it as it starts. */
    data class SetTouchControls(val mode: TouchControlsMode) : SettingsIntent

    /** The controls' opacity at rest, kept in range and on a step; the game reads it as it starts. */
    data class SetTouchOpacity(val opacity: Float) : SettingsIntent

    data class ShareCrashReport(val name: String) : SettingsIntent

    /** The first press asks to confirm; the second on the same report deletes it. */
    data class DeleteCrashReport(val name: String) : SettingsIntent

    /** Planet is always the app's icon; with the Starship pinned this says how to remove it. */
    data object PressPlanet : SettingsIntent

    /** Gets the art, pins, redraws or saves the Starship, whichever fits its state now. */
    data class PressStarship(val onBottomScreen: Boolean) : SettingsIntent

    /** Opens the system Save dialog for the Starship icon's picture. */
    data object SaveStarshipPicture : SettingsIntent

    /** The document picked in the Save dialog, or null when it was canceled. */
    data class StarshipPictureTarget(val uri: String?) : SettingsIntent

    /** The top screen's Settings is showing with the app in front (true) or not anymore (false). */
    data class AppIconVisible(val visible: Boolean) : SettingsIntent
}

sealed interface SettingsEffect {
    /** Open the share sheet for [target]; only the top screen's activity collects this. */
    data class Share(val target: ShareTarget) : SettingsEffect

    /** Open the system Save dialog for the Starship icon's PNG; only the top screen's activity collects this. */
    data object PickStarshipPictureTarget : SettingsEffect

    /** Open the system file picker for a driver zip; only the top screen's activity collects this. */
    data object PickDriverZip : SettingsEffect
}

/** How often, and how many times, Home looks again for a crash the system hasn't recorded yet. */
internal const val PENDING_START_RETRY_MS = 1000L
internal const val PENDING_START_RETRIES = 5

/** What the view model keeps itself, beside the saved settings. */
private data class FilesState(
    val files: GameDataStatus? = null,
    val failed: Boolean = false,
    val confirmDelete: String? = null,
    val notice: SettingsNotice? = null,
    val hasSecondScreen: Boolean = false,
    val hasCutout: Boolean = false,
    val refocusScreenSwitch: Boolean = false,
    val confirmClearArt: Long? = null,
    val themeArtReadyCount: Int = 0,
    val drivers: DriverStoreState? = null,
    val driverImport: DriverImport? = null,
)

/**
 * The Settings tab, shared by both screens: the top screen's list, the deck's list and the
 * theme on each screen all follow [state].
 */
@HiltViewModel
class SettingsViewModel @Inject constructor(
    private val repository: SettingsRepository,
    private val gameData: GameDataRepository,
    private val themeArt: ThemeArtRepository,
    private val driverStore: DriverStoreRepository,
    starshipShortcut: StarshipShortcut = StarshipShortcut.None,
) : ViewModel() {

    private val filesState = MutableStateFlow(FilesState())
    private val effectChannel = Channel<SettingsEffect>(Channel.BUFFERED)
    private var refreshing: Job? = null
    private var resumeLook: Job? = null

    /** Cancel was pressed, so the build ending on the old art isn't announced as ready. */
    private var artCanceled = false

    val effects: Flow<SettingsEffect> = effectChannel.receiveAsFlow()

    /** The saved "Use the second screen" choice, then each change; no default before the first read. */
    val useSecondScreen: Flow<Boolean> = repository.settings.map { it.useSecondScreen }.distinctUntilChanged()

    /** The saved "Avoid camera cutout" choice, then each change; no default before the first read. */
    val avoidCutout: Flow<Boolean> = repository.settings.map { it.avoidCutout }.distinctUntilChanged()

    /** The saved theme, then each change; no default before the first read. */
    val theme: Flow<ThemeChoice> = repository.settings.map { it.theme }.distinctUntilChanged()

    private val appIcon = AppIconController(
        scope = viewModelScope,
        shortcut = starshipShortcut,
        themeArt = themeArt,
        files = { filesState.value.files },
        pickPictureTarget = { effectChannel.send(SettingsEffect.PickStarshipPictureTarget) },
    )

    val state: StateFlow<SettingsUiState> = combine(
        repository.settings,
        filesState,
        themeArt.state,
        appIcon.status,
    ) { settings, files, art, icon ->
        SettingsUiState(
            animateStars = settings.animateStars,
            shipPosition = settings.shipPosition,
            shipSize = settings.shipSize,
            drivers = files.drivers,
            driverImport = files.driverImport,
            useSecondScreen = settings.useSecondScreen,
            theme = settings.theme,
            hasSecondScreen = files.hasSecondScreen,
            avoidCutout = settings.avoidCutout,
            hasCutout = files.hasCutout,
            showPauseButton = settings.showPauseButton,
            files = files.files,
            filesFailed = files.failed,
            confirmDelete = files.confirmDelete,
            notice = files.notice,
            refocusScreenSwitch = files.refocusScreenSwitch,
            loaded = true,
            themeArt = art,
            useGameArt = settings.useGameArt,
            starPointer = settings.starPointer,
            galaxyBannerDismissed = settings.galaxyBannerDismissed,
            confirmClearArt = files.confirmClearArt,
            themeArtReadyCount = files.themeArtReadyCount,
            touchControls = settings.touchControls,
            touchOpacity = settings.touchOpacity,
            appIcon = icon,
        )
    }.stateIn(viewModelScope, SharingStarted.Eagerly, SettingsUiState())

    init {
        refresh()
        viewModelScope.launch { announceReadyArt() }
    }

    fun onIntent(intent: SettingsIntent) {
        if (!intent.keepsDeleteConfirmation()) filesState.update { it.copy(confirmDelete = null) }
        if (!intent.keepsClearArtConfirmation()) filesState.update { it.copy(confirmClearArt = null) }
        when (intent) {
            // A failed save leaves the switch where it was, which is the feedback.
            is SettingsIntent.SetAnimateStars -> viewModelScope.launch { repository.setAnimateStars(intent.on) }
            is SettingsIntent.MoveShip -> ShipPosition.clamped(intent.x, intent.y)?.let { position ->
                viewModelScope.launch { repository.setShipPosition(position) }
            }
            SettingsIntent.ResetShipPosition -> viewModelScope.launch { repository.setShipPosition(null) }
            is SettingsIntent.SetShipSize -> viewModelScope.launch { repository.setShipSize(intent.size) }
            SettingsIntent.Refresh -> {
                refresh()
                appIcon.check(resumed = false)
            }
            SettingsIntent.Resumed -> resumed()
            is SettingsIntent.SelectDriver -> {
                clearDriverImport()
                viewModelScope.launch { driverStore.select(intent.key).onSuccess { loadDrivers() } }
            }
            SettingsIntent.UseDriverFolderPackage -> {
                clearDriverImport()
                viewModelScope.launch { driverStore.useFolderPackage().onSuccess { loadDrivers() } }
            }
            SettingsIntent.ImportDriver -> if (filesState.value.driverImport != DriverImport.Importing) {
                viewModelScope.launch { effectChannel.send(SettingsEffect.PickDriverZip) }
            }
            is SettingsIntent.DriverZipPicked -> intent.uri?.let { importDriver(it) }
            is SettingsIntent.SetTheme -> when {
                !canChoose(intent.choice) -> Unit
                intent.choice == ThemeChoice.Galaxy -> viewModelScope.launch { pickGalaxy() }
                else -> viewModelScope.launch { repository.setTheme(intent.choice) }
            }
            SettingsIntent.BuildThemeArt -> themeArt.build()
            SettingsIntent.CancelThemeArt -> if (themeArt.state.value is ThemeArtState.Building) {
                artCanceled = true
                appIcon.cancelArt()
                themeArt.cancel()
            }
            SettingsIntent.ClearThemeArt -> clearArt()
            is SettingsIntent.SetUseGameArt -> viewModelScope.launch {
                repository.setUseGameArt(intent.on).onSuccess {
                    if (intent.on && state.value.theme == ThemeChoice.Galaxy && themeArt.state.value == ThemeArtState.None) {
                        themeArt.build()
                    }
                }
            }
            is SettingsIntent.SetStarPointer -> viewModelScope.launch { repository.setStarPointer(intent.on) }
            SettingsIntent.TryGalaxy -> viewModelScope.launch {
                repository.setGalaxyBannerDismissed()
                // Home may have seen the game files arrive before this screen looked.
                if (!canChoose(ThemeChoice.Galaxy)) load()
                if (canChoose(ThemeChoice.Galaxy)) pickGalaxy()
            }
            SettingsIntent.DismissGalaxyBanner -> viewModelScope.launch { repository.setGalaxyBannerDismissed() }
            is SettingsIntent.SetUseSecondScreen -> {
                filesState.update { it.copy(refocusScreenSwitch = true) }
                viewModelScope.launch {
                    // Not saved, so the layout stays and nothing will spend it.
                    repository.setUseSecondScreen(intent.on).onFailure {
                        filesState.update { it.copy(refocusScreenSwitch = false) }
                    }
                }
            }
            SettingsIntent.ScreenSwitchRefocusDone -> filesState.update { it.copy(refocusScreenSwitch = false) }
            is SettingsIntent.SecondScreenPresent -> filesState.update { it.copy(hasSecondScreen = intent.present) }
            is SettingsIntent.SetAvoidCutout -> viewModelScope.launch { repository.setAvoidCutout(intent.on) }
            is SettingsIntent.SetShowPauseButton -> viewModelScope.launch { repository.setShowPauseButton(intent.show) }
            is SettingsIntent.CutoutPresent -> filesState.update { it.copy(hasCutout = intent.present) }
            is SettingsIntent.SetTouchControls -> viewModelScope.launch { repository.setTouchControls(intent.mode) }
            is SettingsIntent.SetTouchOpacity -> viewModelScope.launch { repository.setTouchOpacity(intent.opacity) }
            is SettingsIntent.ShareCrashReport -> share(intent.name)
            is SettingsIntent.DeleteCrashReport -> delete(intent.name)
            SettingsIntent.PressPlanet -> appIcon.pressPlanet()
            is SettingsIntent.PressStarship -> {
                appIcon.pressStarship(intent.onBottomScreen)
                if (state.value.starshipArt == StarshipArt.NeedsGameFiles) refresh()
            }
            SettingsIntent.SaveStarshipPicture -> appIcon.savePicture()
            is SettingsIntent.StarshipPictureTarget -> appIcon.writePicture(intent.uri)
            is SettingsIntent.AppIconVisible -> appIcon.setVisible(intent.visible)
        }
    }

    private fun SettingsIntent.keepsDeleteConfirmation(): Boolean = this is SettingsIntent.DeleteCrashReport || passive()

    private fun SettingsIntent.keepsClearArtConfirmation(): Boolean = this == SettingsIntent.ClearThemeArt || passive()

    /** Intents the player didn't press, which leave a pending confirmation alone. */
    private fun SettingsIntent.passive(): Boolean =
        this is SettingsIntent.SecondScreenPresent || this is SettingsIntent.CutoutPresent ||
            this == SettingsIntent.ScreenSwitchRefocusDone || this is SettingsIntent.AppIconVisible ||
            this is SettingsIntent.StarshipPictureTarget || this is SettingsIntent.DriverZipPicked

    /** Read from what this view model holds, so it is current inside a coroutine too. */
    private fun canChoose(theme: ThemeChoice): Boolean =
        !theme.needsGameFiles || filesState.value.files?.gameFiles?.present == true

    /** The palette applies at once; the art is built when there is none yet and game art is on. */
    private suspend fun pickGalaxy() {
        repository.setTheme(ThemeChoice.Galaxy).onSuccess {
            val art = themeArt.state.value
            val useGameArt = repository.settings.first().useGameArt
            if (useGameArt && art !is ThemeArtState.Ready && art !is ThemeArtState.Building) themeArt.build()
        }
    }

    private fun clearArt() {
        if (filesState.value.confirmClearArt == null) {
            viewModelScope.launch {
                val bytes = themeArt.savedBytes()
                filesState.update { it.copy(confirmClearArt = bytes) }
            }
            return
        }
        filesState.update { it.copy(confirmClearArt = null) }
        themeArt.clear()
    }

    /** Counts each watched build that ends with art; a silent rebuild never shows Building. */
    private suspend fun announceReadyArt() {
        var previous: ThemeArtState? = null
        themeArt.state.collect { now ->
            if (previous is ThemeArtState.Building && now is ThemeArtState.Ready && !artCanceled) {
                filesState.update { it.copy(themeArtReadyCount = it.themeArtReadyCount + 1) }
            }
            if (now !is ThemeArtState.Building) artCanceled = false
            previous = now
        }
    }

    /** Both screens ask as the tab shows; one look at a time is enough. */
    private fun refresh() {
        if (refreshing?.isActive == true) return
        refreshing = viewModelScope.launch { load() }
    }

    private fun resumed() {
        resumeLook?.cancel()
        resumeLook = viewModelScope.launch {
            // A look that started before the game ended may have read the old records.
            refreshing?.join()
            load()
            repeat(PENDING_START_RETRIES) {
                if (filesState.value.drivers?.startPending != true) return@launch
                delay(PENDING_START_RETRY_MS)
                loadDrivers()
            }
        }
    }

    private suspend fun load() {
        gameData.status().fold(
            onSuccess = { files -> filesState.update { it.copy(files = files, failed = false) } },
            onFailure = { filesState.update { it.copy(failed = true) } },
        )
        loadDrivers()
    }

    /** Another choice makes "X is in use" or the last failure out of date; an import under way stays. */
    private fun clearDriverImport() {
        filesState.update { if (it.driverImport == DriverImport.Importing) it else it.copy(driverImport = null) }
    }

    private fun importDriver(uri: String) {
        if (filesState.value.driverImport == DriverImport.Importing) return
        filesState.update { it.copy(driverImport = DriverImport.Importing) }
        viewModelScope.launch {
            val outcome = driverStore.useZipPackage(uri).fold(
                onSuccess = { DriverImport.InUse(it.name) },
                onFailure = { DriverImport.failed(it) },
            )
            loadDrivers()
            filesState.update { it.copy(driverImport = outcome) }
        }
    }

    /** A failed look keeps what was shown; the next refresh tries again. */
    private suspend fun loadDrivers() {
        driverStore.state().onSuccess { drivers -> filesState.update { it.copy(drivers = drivers) } }
    }

    private fun share(name: String) {
        viewModelScope.launch {
            gameData.shareCrashReport(name).fold(
                onSuccess = {
                    filesState.update { it.copy(notice = null) }
                    effectChannel.send(SettingsEffect.Share(it))
                },
                onFailure = { filesState.update { it.copy(notice = SettingsNotice.ShareFailed) } },
            )
        }
    }

    private fun delete(name: String) {
        if (filesState.value.confirmDelete != name) {
            filesState.update { it.copy(confirmDelete = name, notice = null) }
            return
        }
        filesState.update { it.copy(confirmDelete = null) }
        viewModelScope.launch {
            val notice = gameData.deleteCrashReport(name).fold(onSuccess = { null }, onFailure = { SettingsNotice.DeleteFailed })
            filesState.update { it.copy(notice = notice) }
            load()
        }
    }
}
