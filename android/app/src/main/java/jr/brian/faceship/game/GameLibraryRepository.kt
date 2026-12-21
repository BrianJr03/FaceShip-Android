package jr.brian.faceship.game

import android.content.Context
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** [GameLibrary]'s status for the home screen, read off the main thread. */
interface GameLibraryRepository {
    suspend fun status(): GameLibraryStatus

    companion object {
        /** Always ready, for tests and previews that aren't about the library. */
        val Ready: GameLibraryRepository = object : GameLibraryRepository {
            override suspend fun status(): GameLibraryStatus =
                GameLibraryStatus.Ready(File(GameLibrary.FILE_NAME), bundled = true)
        }
    }
}

class DeviceGameLibraryRepository @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : GameLibraryRepository {
    override suspend fun status(): GameLibraryStatus = withContext(Dispatchers.IO) { GameLibrary.status(context) }
}
