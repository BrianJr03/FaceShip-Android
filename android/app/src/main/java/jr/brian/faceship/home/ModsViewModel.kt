package jr.brian.faceship.home

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.BuildConfig
import jr.brian.faceship.game.GameLibraryRepository
import jr.brian.faceship.mods.CoverRepository
import jr.brian.faceship.mods.ModRepository
import jr.brian.faceship.safemode.SafeModeStore
import jr.brian.faceship.settings.GameDataRepository
import jr.brian.faceship.themeart.ThemeArtRepository
import jr.brian.faceship.ui.userReason
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * The home screen's mod list. Changes show at once and are saved in the order made; the enabled
 * list's order is the load order (the first wins where two mods replace the same file), and a mod
 * turned on goes to its end. A mod picked up with Y moves in memory only, and is saved when dropped.
 */
@HiltViewModel
class ModsViewModel @Inject constructor(
    private val repository: ModRepository,
    private val gameData: GameDataRepository,
    private val safeMode: SafeModeStore,
    saved: SavedStateHandle = SavedStateHandle(),
    private val covers: CoverRepository = CoverRepository.None,
    private val themeArt: ThemeArtRepository = ThemeArtRepository.None,
    private val gameLibrary: GameLibraryRepository = GameLibraryRepository.Ready,
) : ViewModel() {

    private val fakeNoGameFiles = BuildConfig.DEV_EXTRAS && saved.get<Boolean>(EXTRA_FAKE_NO_GAME_FILES) == true
    private val fakeNoGameLibrary = BuildConfig.DEV_EXTRAS && saved.get<Boolean>(EXTRA_FAKE_NO_GAME_LIBRARY) == true
    private val scratchGameFiles = saved.get<String>(EXTRA_GAME_FILES_DIR)?.takeIf { BuildConfig.DEV_EXTRAS }
    private var watchingGameFiles = false
    private var gameFilesJob: Job? = null

    private val _state = MutableStateFlow(ModsUiState())
    val state: StateFlow<ModsUiState> = _state.asStateFlow()

    private val _effects = Channel<ModsEffect>(Channel.BUFFERED)
    val effects: Flow<ModsEffect> = _effects.receiveAsFlow()

    // Disk work runs one at a time in the order asked (Mutex is fair), so a load or Play sees
    // every earlier save.
    private val disk = Mutex()

    private var installed: List<String> = emptyList()
    private var enabled: List<String> = emptyList()
    private var xmls: Map<String, List<String>> = emptyMap()
    private var coverUrls: Map<String, String> = emptyMap()
    private var backfillJob: Job? = null

    // The load order from before the carried mod was picked up, to put it back on cancel.
    private var carryOrigin: List<String>? = null
    private var carried: String? = null

    fun onIntent(intent: ModsIntent) {
        when (intent) {
            ModsIntent.Refresh -> refresh()
            // The game files may have changed while away (a new dump, say): saved art follows them.
            ModsIntent.Resumed -> themeArt.refresh()
            is ModsIntent.WatchGameFiles -> {
                watchingGameFiles = intent.on
                updateGameFilesWatch()
            }
            is ModsIntent.Toggle -> if (carried == null) toggle(intent.name)
            is ModsIntent.TurnOff -> {
                cancelCarry()
                if (intent.name in enabled) save(enabled - intent.name)
            }
            is ModsIntent.MoveUp -> if (carried == null) move(intent.name, -1)
            is ModsIntent.MoveDown -> if (carried == null) move(intent.name, 1)
            is ModsIntent.MoveTo -> if (carried == null) moveTo(intent.name, intent.index)
            is ModsIntent.Import -> import(intent.uri)
            ModsIntent.TurnOnInstalled -> turnOnInstalled()
            is ModsIntent.TurnOnNew -> turnOnNew(intent.mods, intent.play)
            is ModsIntent.ApplyLoadout -> applyLoadout(intent.mods)
            ModsIntent.Play -> {
                drop()
                play()
            }
            ModsIntent.OpenSetup -> openSetup()
            ModsIntent.DismissMessage -> _state.update { it.copy(message = null) }
            is ModsIntent.GameImported -> _state.update {
                it.copy(message = HomeMessage.GameImported(intent.files, intent.bytes, intent.hdPack))
            }
            is ModsIntent.SelectMod -> if (carried == null) _state.update { it.copy(selectedMod = intent.name) }
            ModsIntent.PickArchive -> if (!_state.value.importing) _effects.trySend(ModsEffect.PickArchive)
            is ModsIntent.PickUp -> pickUp(intent.name)
            is ModsIntent.MoveCarried -> moveCarried(intent.by)
            ModsIntent.Drop -> drop()
            ModsIntent.CancelCarry -> cancelCarry()
        }
    }

    private fun refresh() {
        viewModelScope.launch {
            disk.withLock {
                val status = gameData.status()
                val library = librarySetup(gameLibrary.status(), fakeNoGameLibrary)
                val scratch = scratchGameFiles?.let { gameData.gameFiles(it) }
                val failure = load()
                _state.update { state ->
                    state.copy(
                        loading = false,
                        setup = gameSetup(status, fakeNoGameFiles, state.setup, scratch, library),
                        mods = items(),
                        carrying = carried,
                        message = when {
                            failure != null -> HomeMessage.LoadFailed(failure.userReason())
                            state.message is HomeMessage.LoadFailed -> null
                            else -> state.message
                        },
                    )
                }
                updateGameFilesWatch()
            }
        }
    }

    /** While the screen is started and the checklist shows, reloads once copied game files settle. */
    private fun updateGameFilesWatch() {
        val state = _state.value
        if (!watchingGameFiles || state.loading || state.gameFilesPresent) {
            gameFilesJob?.cancel()
            gameFilesJob = null
            return
        }
        if (gameFilesJob?.isActive == true) return
        gameFilesJob = viewModelScope.launch {
            awaitGameFiles(
                read = {
                    gameData.gameFiles(scratchGameFiles).map { snapshot ->
                        if (fakeNoGameFiles) snapshot.copy(folder = snapshot.folder.copy(present = false)) else snapshot
                    }
                },
            )
            refresh()
            themeArt.refresh()
        }
    }

    private fun toggle(name: String) {
        if (name !in installed) return
        save(if (name in enabled) enabled - name else enabled + name)
    }

    private fun move(name: String, by: Int) {
        val from = enabled.indexOf(name)
        val to = from + by
        if (from < 0 || to !in enabled.indices) return
        save(enabled.moved(from, to))
    }

    private fun moveTo(name: String, index: Int) {
        val from = enabled.indexOf(name)
        if (from < 0) return
        val to = index.coerceIn(enabled.indices)
        if (to != from) save(enabled.moved(from, to))
    }

    private fun pickUp(name: String) {
        if (carried != null || name !in enabled) return
        carryOrigin = enabled
        carried = name
        _state.update { it.copy(carrying = name, selectedMod = name) }
    }

    private fun moveCarried(by: Int) {
        val name = carried ?: return
        val from = enabled.indexOf(name)
        val to = (from + by).coerceIn(enabled.indices)
        if (from < 0 || to == from) return
        enabled = enabled.moved(from, to)
        _state.update { it.copy(mods = items()) }
    }

    private fun drop() {
        val origin = carryOrigin ?: return
        endCarry()
        if (enabled != origin) save(enabled) else _state.update { it.copy(carrying = null) }
    }

    private fun cancelCarry() {
        enabled = carryOrigin ?: return
        endCarry()
        _state.update { it.copy(mods = items(), carrying = null) }
    }

    private fun endCarry() {
        carryOrigin = null
        carried = null
    }

    private fun turnOnInstalled() {
        val message = _state.value.message as? HomeMessage.Installed ?: return
        _state.update { it.copy(message = null) }
        val turnOn = message.mods.filter { it in installed && it !in enabled }
        if (turnOn.isNotEmpty()) save(enabled + turnOn)
    }

    /** Reads the folder first: the new mods aren't in [installed] until it is read again. */
    private fun turnOnNew(names: List<String>, play: Boolean) {
        viewModelScope.launch {
            val failure = disk.withLock { load() }
            _state.update { state ->
                state.copy(mods = items(), message = failure?.let { HomeMessage.LoadFailed(it.userReason()) } ?: state.message)
            }
            val turnOn = names.filter { it in installed && it !in enabled }
            if (turnOn.isNotEmpty()) save(enabled + turnOn)
            // Queued behind the save on the same lock, so the game reads the new list.
            if (play) play()
        }
    }

    /** Reads the folder first, so a loadout's mods deleted since it was saved are skipped. */
    private fun applyLoadout(mods: List<String>) {
        cancelCarry()
        viewModelScope.launch {
            val failure = disk.withLock { load() }
            val missing = mods.filterNot { it in installed }.distinct()
            _state.update { state ->
                state.copy(
                    mods = items(),
                    message = when {
                        failure != null -> HomeMessage.LoadFailed(failure.userReason())
                        missing.isNotEmpty() -> HomeMessage.LoadoutMissing(missing)
                        state.message is HomeMessage.LoadoutMissing -> null
                        else -> state.message
                    },
                )
            }
            if (failure != null) return@launch
            val next = mods.filter { it in installed }.distinct()
            if (next != enabled) save(next)
        }
    }

    private fun save(next: List<String>) {
        val turnedOn = next.lastOrNull { it !in enabled }
        enabled = next
        _state.update { it.copy(mods = items(), carrying = carried) }
        viewModelScope.launch {
            disk.withLock {
                repository.setEnabledMods(next).onSuccess {
                    turnedOn?.let { safeMode.setLastEnabledMod(it) }
                }.onFailure { error ->
                    load()
                    _state.update {
                        it.copy(mods = items(), carrying = carried, message = HomeMessage.SaveFailed(error.userReason()))
                    }
                }
            }
        }
    }

    private fun import(uri: String) {
        if (_state.value.importing) return
        _state.update { it.copy(importing = true, message = null) }
        viewModelScope.launch {
            disk.withLock {
                val message = repository.installFromUri(uri).fold(
                    onSuccess = { made ->
                        load()
                        if (made.isEmpty()) HomeMessage.ImportEmpty else HomeMessage.Installed(made)
                    },
                    onFailure = { HomeMessage.ImportFailed(it.userReason()) },
                )
                val first = (message as? HomeMessage.Installed)?.mods?.firstOrNull()
                _state.update {
                    it.copy(
                        importing = false,
                        mods = items(),
                        carrying = carried,
                        message = message,
                        selectedMod = first ?: it.selectedMod,
                    )
                }
                if (first != null) _effects.send(ModsEffect.Imported)
            }
        }
    }

    private fun play() {
        if (_state.value.setupNeeded) return openSetup()
        if (!_state.value.canPlay) return
        viewModelScope.launch {
            disk.withLock { }
            _effects.send(ModsEffect.StartGame)
        }
    }

    private fun openSetup() {
        _state.update { it.copy(setupAsked = it.setupAsked + 1) }
        _effects.trySend(ModsEffect.OpenSetup)
    }

    /** Reads the mods folder and the enabled list; the failure, if either read failed. */
    private suspend fun load(): Throwable? {
        val mods = repository.listMods().getOrElse { return it }
        val names = mods.map { it.name }
        val on = repository.enabledMods().getOrElse { return it }
        installed = names
        // What is on disk replaces a carried mod's unsaved place.
        endCarry()
        xmls = mods.associate { it.name to it.xmls }
        // Names of folders no longer there are dropped from the list on the next save.
        enabled = on.filter { it in names }.distinct()
        coverUrls = covers.covers(names)
        backfill()
        return null
    }

    /** Looks up covers for mods without one, off the disk lock; each mod is looked up once. */
    private fun backfill() {
        if (backfillJob?.isActive == true) return
        backfillJob = viewModelScope.launch {
            val found = covers.backfill(installed)
            if (found.isEmpty()) return@launch
            coverUrls = coverUrls + found
            _state.update { it.copy(mods = items()) }
        }
    }

    private fun items(): List<ModItem> {
        val on = enabled.mapIndexed { i, name ->
            ModItem(
                name = name,
                enabled = true,
                position = i + 1,
                canMoveUp = i > 0,
                canMoveDown = i < enabled.lastIndex,
                xmls = xmls[name].orEmpty(),
                thumbnailUrl = coverUrls[name],
            )
        }
        val off = installed
            .filterNot { it in enabled }
            .sortedWith(String.CASE_INSENSITIVE_ORDER)
            .map { ModItem(name = it, enabled = false, xmls = xmls[it].orEmpty(), thumbnailUrl = coverUrls[it]) }
        return on + off
    }

    companion object {
        /** adb, with the game files in place: am start -S -n jr.brian.faceship/.HomeActivity --ez fake_no_game_files true */
        const val EXTRA_FAKE_NO_GAME_FILES = "fake_no_game_files"

        /** adb, to try the checklist without moving the real game files: reads files/<name> instead of extracted/. */
        const val EXTRA_GAME_FILES_DIR = "game_files_dir"

        /** adb, with the game library in place: am start -S -n jr.brian.faceship/.HomeActivity --ez fake_no_game_library true */
        const val EXTRA_FAKE_NO_GAME_LIBRARY = "fake_no_game_library"
    }
}
