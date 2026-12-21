package jr.brian.faceship.drivers

import android.app.ActivityManager
import android.content.Context
import android.util.Log
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject

/** The system's record of how the app's processes ended, newest first. */
interface GameExitSource {
    /** The game's process name, as [GameExit.processName] has it. */
    val gameProcess: String

    /** Blocking; called on the IO dispatcher. Empty when the system has none or won't say. */
    fun exits(): List<GameExit>
}

class DeviceGameExitSource @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : GameExitSource {

    override val gameProcess: String = context.packageName + GAME_PROCESS_SUFFIX

    override fun exits(): List<GameExit> {
        val manager = context.getSystemService(ActivityManager::class.java) ?: return emptyList()
        return try {
            manager.getHistoricalProcessExitReasons(context.packageName, 0, MAX_EXITS)
                .map { GameExit(it.processName, it.pid, it.timestamp, it.reason, it.status) }
        } catch (e: RuntimeException) {
            Log.w(TAG, "process exit records unavailable", e)
            emptyList()
        }
    }

    private companion object {
        const val TAG = "FaceShip"
        const val GAME_PROCESS_SUFFIX = ":game"
        const val MAX_EXITS = 16
    }
}
