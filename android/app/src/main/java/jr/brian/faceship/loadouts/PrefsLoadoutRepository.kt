package jr.brian.faceship.loadouts

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import dagger.hilt.android.qualifiers.ApplicationContext
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Loadouts as one JSON document in their own preferences file (`loadouts`), with a schema
 * [VERSION]. Unreadable data reads as no loadouts. Writes run one at a time.
 */
@Singleton
class PrefsLoadoutRepository internal constructor(
    private val prefs: Lazy<SharedPreferences>,
    private val io: CoroutineDispatcher,
    private val newId: () -> String,
) : LoadoutRepository {

    @Inject
    constructor(@ApplicationContext context: Context) : this(
        prefs = lazy { context.getSharedPreferences(PREFS, Context.MODE_PRIVATE) },
        io = Dispatchers.IO,
        newId = { UUID.randomUUID().toString() },
    )

    private val writes = Mutex()

    override val saved: Flow<SavedLoadouts> = callbackFlow {
        val store = prefs.value
        val listener = SharedPreferences.OnSharedPreferenceChangeListener { changed, key ->
            if (key == KEY_DATA) trySend(changed.read())
        }
        store.registerOnSharedPreferenceChangeListener(listener)
        send(store.read())
        awaitClose { store.unregisterOnSharedPreferenceChangeListener(listener) }
    }.distinctUntilChanged().flowOn(io)

    override suspend fun create(name: String, mods: List<String>): Result<Loadout> = change { saved ->
        val clean = checkedName(name, saved, except = null)
        val made = Loadout(id = newId(), name = clean, mods = mods.distinct())
        SavedLoadouts(loadouts = saved.loadouts + made, activeId = made.id) to made
    }

    override suspend fun rename(id: String, name: String): Result<Unit> = change { saved ->
        check(saved.loadouts.any { it.id == id }) { "no loadout $id" }
        val clean = checkedName(name, saved, except = id)
        saved.copy(loadouts = saved.loadouts.map { if (it.id == id) it.copy(name = clean) else it }) to Unit
    }

    override suspend fun delete(id: String): Result<Unit> = change { saved ->
        check(saved.loadouts.any { it.id == id }) { "no loadout $id" }
        SavedLoadouts(
            loadouts = saved.loadouts.filterNot { it.id == id },
            activeId = saved.activeId.takeUnless { it == id },
        ) to Unit
    }

    override suspend fun setActive(id: String): Result<Unit> = change { saved ->
        check(saved.loadouts.any { it.id == id }) { "no loadout $id" }
        saved.copy(activeId = id) to Unit
    }

    /** Reads, applies [work] and writes back what it returns, failing if the write didn't stick. */
    private suspend fun <T> change(work: (SavedLoadouts) -> Pair<SavedLoadouts, T>): Result<T> =
        withContext(io) {
            writes.withLock {
                runCatching {
                    val store = prefs.value
                    val (next, answer) = work(store.read())
                    val json = next.toJson()
                    store.edit(commit = true) { putString(KEY_DATA, json) }
                    check(store.getString(KEY_DATA, null) == json) { "loadouts not saved" }
                    answer
                }
            }
        }

    private fun checkedName(raw: String, saved: SavedLoadouts, except: String?): String {
        val clean = LoadoutName.clean(raw)
        require(clean.isNotEmpty()) { "a loadout needs a name" }
        if (saved.loadouts.any { it.id != except && it.name.equals(clean, ignoreCase = true) }) {
            throw LoadoutNameTakenException(clean)
        }
        return clean
    }

    private fun SharedPreferences.read(): SavedLoadouts {
        val raw = getString(KEY_DATA, null) ?: return SavedLoadouts()
        return runCatching { parse(JSONObject(raw)) }.getOrDefault(SavedLoadouts())
    }

    private fun parse(json: JSONObject): SavedLoadouts {
        val list = json.optJSONArray(KEY_LOADOUTS) ?: JSONArray()
        val loadouts = List(list.length()) { i ->
            val item = list.getJSONObject(i)
            val mods = item.getJSONArray(KEY_MODS)
            Loadout(
                id = item.getString(KEY_ID),
                name = item.getString(KEY_NAME),
                mods = List(mods.length()) { mods.getString(it) },
            )
        }
        val active = json.optString(KEY_ACTIVE).takeIf { id -> loadouts.any { it.id == id } }
        return SavedLoadouts(loadouts, active)
    }

    private fun SavedLoadouts.toJson(): String = JSONObject()
        .put(KEY_VERSION, VERSION)
        .put(KEY_ACTIVE, activeId ?: "")
        .put(
            KEY_LOADOUTS,
            JSONArray(
                loadouts.map {
                    JSONObject().put(KEY_ID, it.id).put(KEY_NAME, it.name).put(KEY_MODS, JSONArray(it.mods))
                },
            ),
        )
        .toString()

    internal companion object {
        const val PREFS = "loadouts"
        const val KEY_DATA = "loadouts_json"
        const val VERSION = 1
        const val KEY_VERSION = "version"
        const val KEY_ACTIVE = "active"
        const val KEY_LOADOUTS = "loadouts"
        const val KEY_ID = "id"
        const val KEY_NAME = "name"
        const val KEY_MODS = "mods"
    }
}
