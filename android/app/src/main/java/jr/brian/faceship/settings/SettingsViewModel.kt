package jr.brian.faceship.settings

import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.R
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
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
    val driver: DriverChoice = AppSettings().driver,
    val useSecondScreen: Boolean = AppSettings().useSecondScreen,
    val theme: ThemeChoice = AppSettings().theme,
    /** The device has a second display right now; the Screens section shows only then. */
    val hasSecondScreen: Boolean = false,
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
) {
    /** The game's files were found the last time they were looked at. */
    val gameFilesPresent: Boolean get() = files?.gameFiles?.present == true

    /** [theme] can be picked now; one that needs the game's files waits for them. */
    fun canChoose(theme: ThemeChoice): Boolean = !theme.needsGameFiles || gameFilesPresent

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

    data class SetDriver(val choice: DriverChoice) : SettingsIntent

    data class SetUseSecondScreen(val on: Boolean) : SettingsIntent

    data class SetTheme(val choice: ThemeChoice) : SettingsIntent

    /**
     * The top-screen Settings that started with [SettingsUiState.refocusScreenSwitch] put focus
     * on the switch (or gave up), so it is spent.
     */
    data object ScreenSwitchRefocusDone : SettingsIntent

    /** From the home screen as displays come and go: whether a second display is there. */
    data class SecondScreenPresent(val present: Boolean) : SettingsIntent

    data class ShareCrashReport(val name: String) : SettingsIntent

    /** The first press asks to confirm; the second on the same report deletes it. */
    data class DeleteCrashReport(val name: String) : SettingsIntent
}

sealed interface SettingsEffect {
    /** Open the share sheet for [target]; only the top screen's activity collects this. */
    data class Share(val target: ShareTarget) : SettingsEffect
}

/** What the view model keeps itself, beside the saved settings. */
private data class FilesState(
    val files: GameDataStatus? = null,
    val failed: Boolean = false,
    val confirmDelete: String? = null,
    val notice: SettingsNotice? = null,
    val hasSecondScreen: Boolean = false,
    val refocusScreenSwitch: Boolean = false,
)

/**
 * The Settings tab, shared by both screens: the top screen's list, the deck's list and the
 * theme on each screen all follow [state].
 */
@HiltViewModel
class SettingsViewModel @Inject constructor(
    private val repository: SettingsRepository,
    private val gameData: GameDataRepository,
) : ViewModel() {

    private val filesState = MutableStateFlow(FilesState())
    private val effectChannel = Channel<SettingsEffect>(Channel.BUFFERED)
    private var refreshing: Job? = null

    val effects: Flow<SettingsEffect> = effectChannel.receiveAsFlow()

    /** The saved "Use the second screen" choice, then each change; no default before the first read. */
    val useSecondScreen: Flow<Boolean> = repository.settings.map { it.useSecondScreen }.distinctUntilChanged()

    /** The saved theme, then each change; no default before the first read. */
    val theme: Flow<ThemeChoice> = repository.settings.map { it.theme }.distinctUntilChanged()

    val state: StateFlow<SettingsUiState> = combine(repository.settings, filesState) { settings, files ->
        SettingsUiState(
            animateStars = settings.animateStars,
            shipPosition = settings.shipPosition,
            shipSize = settings.shipSize,
            driver = settings.driver,
            useSecondScreen = settings.useSecondScreen,
            theme = settings.theme,
            hasSecondScreen = files.hasSecondScreen,
            files = files.files,
            filesFailed = files.failed,
            confirmDelete = files.confirmDelete,
            notice = files.notice,
            refocusScreenSwitch = files.refocusScreenSwitch,
        )
    }.stateIn(viewModelScope, SharingStarted.Eagerly, SettingsUiState())

    init {
        refresh()
    }

    fun onIntent(intent: SettingsIntent) {
        if (!intent.keepsDeleteConfirmation()) filesState.update { it.copy(confirmDelete = null) }
        when (intent) {
            // A failed save leaves the switch where it was, which is the feedback.
            is SettingsIntent.SetAnimateStars -> viewModelScope.launch { repository.setAnimateStars(intent.on) }
            is SettingsIntent.MoveShip -> ShipPosition.clamped(intent.x, intent.y)?.let { position ->
                viewModelScope.launch { repository.setShipPosition(position) }
            }
            SettingsIntent.ResetShipPosition -> viewModelScope.launch { repository.setShipPosition(null) }
            is SettingsIntent.SetShipSize -> viewModelScope.launch { repository.setShipSize(intent.size) }
            SettingsIntent.Refresh -> refresh()
            is SettingsIntent.SetDriver -> viewModelScope.launch { repository.setDriver(intent.choice) }
            is SettingsIntent.SetTheme -> if (state.value.canChoose(intent.choice)) {
                viewModelScope.launch { repository.setTheme(intent.choice) }
            }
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
            is SettingsIntent.ShareCrashReport -> share(intent.name)
            is SettingsIntent.DeleteCrashReport -> delete(intent.name)
        }
    }

    private fun SettingsIntent.keepsDeleteConfirmation(): Boolean =
        this is SettingsIntent.DeleteCrashReport ||
            this is SettingsIntent.SecondScreenPresent ||
            this == SettingsIntent.ScreenSwitchRefocusDone

    /** Both screens ask as the tab shows; one look at a time is enough. */
    private fun refresh() {
        if (refreshing?.isActive == true) return
        refreshing = viewModelScope.launch { load() }
    }

    private suspend fun load() {
        gameData.status().fold(
            onSuccess = { files -> filesState.update { it.copy(files = files, failed = false) } },
            onFailure = { filesState.update { it.copy(failed = true) } },
        )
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
