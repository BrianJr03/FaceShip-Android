package jr.brian.faceship.loadouts

import kotlinx.coroutines.flow.Flow

/** A named set of mods: the ones on, in load order (folder names). */
data class Loadout(val id: String, val name: String, val mods: List<String>) {
    /** Its mods that are [installed], in its order: what switching to it turns on. */
    fun applied(installed: Collection<String>): List<String> = mods.filter { it in installed }.distinct()
}

/** Every saved loadout, oldest first, and the one last saved or switched to. */
data class SavedLoadouts(
    val loadouts: List<Loadout> = emptyList(),
    val activeId: String? = null,
)

object LoadoutName {
    const val MAX_LENGTH = 40

    /** [raw] trimmed and cut to [MAX_LENGTH]; blank means no name. */
    fun clean(raw: String): String = raw.trim().take(MAX_LENGTH).trim()
}

/** Another loadout is already called [name] (names are compared ignoring case). */
class LoadoutNameTakenException(val name: String) : Exception("a loadout is already called $name")

/**
 * The player's saved loadouts. Only the app keeps them; the game reads the enabled list that
 * switching writes. Every call runs off the main thread and reports failure as a [Result].
 */
interface LoadoutRepository {
    /** The saved loadouts, then every change. */
    val saved: Flow<SavedLoadouts>

    /** Saves [mods] as a new loadout called [name] (cleaned) and makes it the active one. */
    suspend fun create(name: String, mods: List<String>): Result<Loadout>

    suspend fun rename(id: String, name: String): Result<Unit>

    suspend fun delete(id: String): Result<Unit>

    suspend fun setActive(id: String): Result<Unit>
}
