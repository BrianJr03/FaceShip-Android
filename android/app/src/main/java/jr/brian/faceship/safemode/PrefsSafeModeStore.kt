package jr.brian.faceship.safemode

import android.content.Context
import androidx.core.content.edit
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Kept in the main process only; the `:game` process never opens these preferences. */
@Singleton
class PrefsSafeModeStore @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : SafeModeStore {

    private val prefs by lazy { context.getSharedPreferences(PREFS, Context.MODE_PRIVATE) }

    override suspend fun lastLaunch(): Long? = withContext(Dispatchers.IO) {
        if (prefs.contains(KEY_LAUNCH)) prefs.getLong(KEY_LAUNCH, 0L) else null
    }

    override suspend fun setLastLaunch(millis: Long?) = withContext(Dispatchers.IO) {
        prefs.edit(commit = true) { if (millis == null) remove(KEY_LAUNCH) else putLong(KEY_LAUNCH, millis) }
    }

    override suspend fun lastEnabledMod(): String? = withContext(Dispatchers.IO) {
        prefs.getString(KEY_LAST_MOD, null)
    }

    override suspend fun setLastEnabledMod(name: String) = withContext(Dispatchers.IO) {
        prefs.edit(commit = true) { putString(KEY_LAST_MOD, name) }
    }

    private companion object {
        const val PREFS = "safe_mode"
        const val KEY_LAUNCH = "last_launch"
        const val KEY_LAST_MOD = "last_enabled_mod"
    }
}
