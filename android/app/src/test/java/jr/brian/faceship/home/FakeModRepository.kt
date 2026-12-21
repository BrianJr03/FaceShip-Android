package jr.brian.faceship.home

import java.io.File
import jr.brian.faceship.game.GameFiles
import jr.brian.faceship.mods.ModBridgeException
import jr.brian.faceship.mods.ModInfo
import jr.brian.faceship.mods.ModRepository

class FakeModRepository(
    folders: List<String> = emptyList(),
    enabled: List<String> = emptyList(),
    private val xmls: Map<String, List<String>> = emptyMap(),
) : ModRepository {
    val folders = folders.toMutableList()
    var enabled: List<String> = enabled
        private set
    val saves = mutableListOf<List<String>>()

    var installResult: Result<List<String>> = Result.success(emptyList())
    var saveError: String? = null
    var listError: String? = null

    override suspend fun listMods(): Result<List<ModInfo>> =
        listError?.let { Result.failure(ModBridgeException(it)) }
            ?: Result.success(folders.map { ModInfo(it, xmls[it].orEmpty()) })

    override suspend fun enabledMods(): Result<List<String>> = Result.success(enabled)

    override suspend fun setEnabledMods(mods: List<String>): Result<Unit> {
        saveError?.let { return Result.failure(ModBridgeException(it)) }
        enabled = mods
        saves += mods
        return Result.success(Unit)
    }

    override suspend fun installZip(zip: File, displayName: String): Result<List<String>> =
        installResult.onSuccess { folders += it }

    override suspend fun installFromUri(uri: String, displayName: String?): Result<List<String>> =
        installResult.onSuccess { folders += it }
}

class FakeGameFiles(var present: Boolean = true) : GameFiles {
    override suspend fun present(): Boolean = present
}
