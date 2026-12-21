package jr.brian.faceship.game

import android.content.Context
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** `extracted/` in the app's external files folder, where GameActivity points the game. */
class DeviceGameFiles @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : GameFiles {

    override suspend fun present(): Boolean = withContext(Dispatchers.IO) {
        val home = context.getExternalFilesDir(null) ?: context.filesDir
        File(home, MARKER).isFile
    }

    private companion object {
        /** Every extracted disc has it; GameActivity passes `extracted/` as `--disc`. */
        const val MARKER = "extracted/sys/main.dol"
    }
}
