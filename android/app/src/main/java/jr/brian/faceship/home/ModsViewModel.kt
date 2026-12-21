package jr.brian.faceship.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.game.GameFiles
import jr.brian.faceship.mods.ModRepository
import jr.brian.faceship.safemode.SafeModeStore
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
 * turned on goes to its end.
 */
@HiltViewModel
class ModsViewModel @Inject constructor(
    private val repository: ModRepository,
    private val gameFiles: GameFiles,
    private val safeMode: SafeModeStore,
) : ViewModel() {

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

    fun onIntent(intent: ModsIntent) {
        when (intent) {
            ModsIntent.Refresh -> refresh()
            is ModsIntent.Toggle -> toggle(intent.name)
            is ModsIntent.TurnOff -> if (intent.name in enabled) save(enabled - intent.name)
            is ModsIntent.MoveUp -> move(intent.name, -1)
            is ModsIntent.MoveDown -> move(intent.name, 1)
            is ModsIntent.Import -> import(intent.uri)
            ModsIntent.TurnOnInstalled -> turnOnInstalled()
            ModsIntent.Play -> play()
            ModsIntent.DismissMessage -> _state.update { it.copy(message = null) }
            is ModsIntent.SelectMod -> _state.update { it.copy(selectedMod = intent.name) }
            ModsIntent.PickZip -> if (!_state.value.importing) _effects.trySend(ModsEffect.PickZip)
        }
    }

    private fun refresh() {
        viewModelScope.launch {
            disk.withLock {
                val present = gameFiles.present()
                val failure = load()
                _state.update { state ->
                    state.copy(
                        loading = false,
                        gameFilesPresent = present,
                        mods = items(),
                        message = when {
                            failure != null -> HomeMessage.LoadFailed(failure.reason())
                            state.message is HomeMessage.LoadFailed -> null
                            else -> state.message
                        },
                    )
                }
            }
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
        save(enabled.toMutableList().apply { add(to, removeAt(from)) })
    }

    private fun turnOnInstalled() {
        val message = _state.value.message as? HomeMessage.Installed ?: return
        _state.update { it.copy(message = null) }
        val turnOn = message.mods.filter { it in installed && it !in enabled }
        if (turnOn.isNotEmpty()) save(enabled + turnOn)
    }

    private fun save(next: List<String>) {
        val turnedOn = next.lastOrNull { it !in enabled }
        enabled = next
        _state.update { it.copy(mods = items()) }
        viewModelScope.launch {
            disk.withLock {
                repository.setEnabledMods(next).onSuccess {
                    turnedOn?.let { safeMode.setLastEnabledMod(it) }
                }.onFailure { error ->
                    load()
                    _state.update {
                        it.copy(mods = items(), message = HomeMessage.SaveFailed(error.reason()))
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
                    onFailure = { HomeMessage.ImportFailed(it.reason()) },
                )
                _state.update { it.copy(importing = false, mods = items(), message = message) }
            }
        }
    }

    private fun play() {
        if (!_state.value.canPlay) return
        viewModelScope.launch {
            disk.withLock { }
            _effects.send(ModsEffect.StartGame)
        }
    }

    /** Reads the mods folder and the enabled list; the failure, if either read failed. */
    private suspend fun load(): Throwable? {
        val mods = repository.listMods().getOrElse { return it }
        val names = mods.map { it.name }
        val on = repository.enabledMods().getOrElse { return it }
        installed = names
        xmls = mods.associate { it.name to it.xmls }
        // Names of folders no longer there are dropped from the list on the next save.
        enabled = on.filter { it in names }.distinct()
        return null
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
            )
        }
        val off = installed
            .filterNot { it in enabled }
            .sortedWith(String.CASE_INSENSITIVE_ORDER)
            .map { ModItem(name = it, enabled = false, xmls = xmls[it].orEmpty()) }
        return on + off
    }

    private fun Throwable.reason(): String = message?.takeIf { it.isNotBlank() } ?: javaClass.simpleName
}
