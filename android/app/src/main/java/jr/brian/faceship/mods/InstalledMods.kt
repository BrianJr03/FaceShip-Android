package jr.brian.faceship.mods

/**
 * The mods folder's [folders] and the GameBanana mod each came from ([gameBananaIds], saved with
 * its cover), to tell which GameBanana mods are installed already so installing one updates it.
 */
data class InstalledMods(
    val folders: List<String> = emptyList(),
    val gameBananaIds: Map<String, Long> = emptyMap(),
) {
    /**
     * The folders of GameBanana mod [modId] titled [name]: those saved with its id, else the one
     * with no id that an install of [name] would make.
     */
    fun foldersOf(modId: Long, name: String): List<String> {
        val byId = folders.filter { gameBananaIds[it] == modId }
        if (byId.isNotEmpty()) return byId
        val folder = folderName(name)
        return folders.filter { it == folder && it !in gameBananaIds }
    }

    fun has(modId: Long, name: String): Boolean = foldersOf(modId, name).isNotEmpty()

    fun has(mod: GbMod): Boolean = has(mod.id, mod.name)

    /**
     * What an install of the mod passes to update it in place: its one folder, its name when it
     * has several (`<name> 1`, `<name> 2`), null when it isn't installed.
     */
    fun updateOf(modId: Long, name: String): String? {
        val found = foldersOf(modId, name)
        return when (found.size) {
            0 -> null
            1 -> found.single()
            else -> name
        }
    }

    companion object {
        private const val ALLOWED = " -_."
        private const val FALLBACK = "mod"

        /** The folder an install names after [name], as the launcher's `mod_install::folder_name`. */
        fun folderName(name: String): String {
            val cleaned = name.map { if (it.isLetterOrDigit() || it in ALLOWED) it else '_' }.joinToString("")
            val trimmed = cleaned.trim().trimStart('.').trimEnd('.', ' ').trim()
            return trimmed.ifEmpty { FALLBACK }
        }
    }
}
