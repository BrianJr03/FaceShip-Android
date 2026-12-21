package jr.brian.faceship.browse

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import jr.brian.faceship.mods.GameBananaRepository
import jr.brian.faceship.mods.GbInstallState
import jr.brian.faceship.mods.GbMod
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * One GameBanana mod's page and the install of one of its files. Installed mods land in the mods
 * folder turned off; Home lists them when it comes back.
 */
@HiltViewModel
class ModDetailsViewModel @Inject constructor(
    private val repository: GameBananaRepository,
    private val network: NetworkStatus,
) : ViewModel() {

    private val _state = MutableStateFlow(ModDetailsUiState())
    val state: StateFlow<ModDetailsUiState> = _state.asStateFlow()

    private var loadJob: Job? = null
    private var installJob: Job? = null

    fun onIntent(intent: ModDetailsIntent) {
        when (intent) {
            is ModDetailsIntent.Open -> open(intent.mod)
            ModDetailsIntent.Close -> close()
            ModDetailsIntent.Retry -> _state.value.mod?.let { load(it) }
            is ModDetailsIntent.Install -> install(intent.fileId)
            ModDetailsIntent.CancelInstall -> cancelInstall()
        }
    }

    private fun open(mod: GbMod) {
        installJob?.cancel()
        _state.value = ModDetailsUiState(mod = mod)
        load(mod)
    }

    private fun close() {
        installJob?.cancel()
        loadJob?.cancel()
        _state.value = ModDetailsUiState()
    }

    private fun load(mod: GbMod) {
        loadJob?.cancel()
        _state.update { it.copy(loading = true, problem = null) }
        loadJob = viewModelScope.launch {
            if (!network.isOnline()) {
                _state.update { it.copy(loading = false, problem = BrowseProblem.Offline) }
                return@launch
            }
            repository.details(mod.id).fold(
                onSuccess = { details -> _state.update { it.copy(loading = false, details = details) } },
                onFailure = { error -> _state.update { it.copy(loading = false, problem = network.problemOf(error)) } },
            )
        }
    }

    private fun install(fileId: Long) {
        val current = _state.value
        if (current.installing) return
        val details = current.details ?: return
        val file = details.files.firstOrNull { it.id == fileId }?.takeIf { it.installable } ?: return
        _state.update { it.copy(install = InstallStatus.Downloading(fileId, 0, file.sizeBytes)) }
        installJob = viewModelScope.launch {
            repository.install(details.id, file, details.name)
                .catch { emit(GbInstallState.Failed(it)) }
                .collect { step -> _state.update { it.copy(install = step.toStatus(fileId)) } }
        }
    }

    private fun cancelInstall() {
        val running = _state.value.install as? InstallStatus.Downloading ?: return
        installJob?.cancel()
        installJob = null
        _state.update { it.copy(install = InstallStatus.Canceled(running.fileId)) }
    }

    private fun GbInstallState.toStatus(fileId: Long): InstallStatus = when (this) {
        is GbInstallState.Downloading -> InstallStatus.Downloading(fileId, doneBytes, totalBytes)
        GbInstallState.Installing -> InstallStatus.Installing(fileId)
        is GbInstallState.Installed ->
            if (folders.isEmpty()) InstallStatus.NoMods(fileId) else InstallStatus.Installed(fileId, folders)
        is GbInstallState.Failed -> InstallStatus.Failed(fileId, network.problemOf(error))
    }
}
