package jr.brian.faceship.home

import jr.brian.faceship.settings.FolderContents
import jr.brian.faceship.settings.GameFilesSnapshot
import kotlinx.coroutines.delay

/** How often the setup checklist looks at the game files folder. */
internal const val GAME_FILES_POLL_MILLIS = 2_000L

/** How long the folder has to stay the same before a copy into it counts as done. */
internal const val GAME_FILES_SETTLE_MILLIS = 5_000L

/**
 * Tells when game files being copied over have landed: the marker is there and the folder has
 * not changed for [settleMillis]. A read that fails or finds no marker starts over.
 */
internal class GameFilesSettle(private val settleMillis: Long = GAME_FILES_SETTLE_MILLIS) {
    private var last: FolderContents? = null
    private var since = 0L

    fun settled(snapshot: Result<GameFilesSnapshot>, nowMillis: Long): Boolean {
        val contents = snapshot.getOrNull()?.takeIf { it.folder.present }?.contents
        if (contents == null) {
            last = null
            return false
        }
        if (contents != last) {
            last = contents
            since = nowMillis
            return false
        }
        return nowMillis - since >= settleMillis
    }
}

/**
 * Reads the folder every [pollMillis] and returns once [GameFilesSettle] says the copy is done.
 * Time is counted in polls, so a slow read only makes the wait longer.
 */
internal suspend fun awaitGameFiles(
    read: suspend () -> Result<GameFilesSnapshot>,
    pollMillis: Long = GAME_FILES_POLL_MILLIS,
    settleMillis: Long = GAME_FILES_SETTLE_MILLIS,
) {
    val settle = GameFilesSettle(settleMillis)
    var elapsed = 0L
    while (!settle.settled(read(), elapsed)) {
        delay(pollMillis)
        elapsed += pollMillis
    }
}
