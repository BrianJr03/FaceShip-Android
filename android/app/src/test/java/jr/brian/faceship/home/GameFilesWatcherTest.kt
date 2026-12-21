package jr.brian.faceship.home

import jr.brian.faceship.settings.FolderContents
import jr.brian.faceship.settings.GameFilesSnapshot
import jr.brian.faceship.settings.GameFolder
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class GameFilesWatcherTest {

    private fun present(files: Int) =
        Result.success(GameFilesSnapshot(GameFolder(present = true, path = "extracted"), FolderContents(files, files * 10L, files.toLong())))

    private val missing = Result.success(GameFilesSnapshot(GameFolder(present = false, path = "extracted")))

    @Test
    fun `settles only once the folder has stayed the same for the settle time`() {
        val settle = GameFilesSettle(settleMillis = 5_000)

        assertFalse(settle.settled(present(1), nowMillis = 0))
        assertFalse(settle.settled(present(1), nowMillis = 4_999))
        assertTrue(settle.settled(present(1), nowMillis = 5_000))
    }

    @Test
    fun `a change while copying restarts the wait`() {
        val settle = GameFilesSettle(settleMillis = 5_000)

        assertFalse(settle.settled(present(1), nowMillis = 0))
        assertFalse(settle.settled(present(2), nowMillis = 4_000))
        assertFalse(settle.settled(present(2), nowMillis = 8_000))
        assertTrue(settle.settled(present(2), nowMillis = 9_000))
    }

    @Test
    fun `a missing marker or a failed read starts over`() {
        val settle = GameFilesSettle(settleMillis = 5_000)

        assertFalse(settle.settled(present(1), nowMillis = 0))
        assertFalse(settle.settled(missing, nowMillis = 3_000))
        assertFalse(settle.settled(present(1), nowMillis = 6_000))
        assertFalse(settle.settled(Result.failure(IllegalStateException("gone")), nowMillis = 7_000))
        assertFalse(settle.settled(present(1), nowMillis = 8_000))
        assertTrue(settle.settled(present(1), nowMillis = 13_000))
    }

    @Test
    fun `never settles while the files stay missing`() {
        val settle = GameFilesSettle(settleMillis = 5_000)

        repeat(10) { assertFalse(settle.settled(missing, nowMillis = it * 10_000L)) }
    }

    @Test
    fun `waits for the copy to land and settle, polling the folder`() = runTest {
        // What the folder holds at each poll: nothing, then a copy growing, then done.
        val reads = ArrayDeque(listOf(missing, missing, present(1), present(5), present(9)))
        var polls = 0
        var done = false
        launch {
            awaitGameFiles(
                read = {
                    polls++
                    reads.removeFirstOrNull() ?: present(9)
                },
                pollMillis = 2_000,
                settleMillis = 5_000,
            )
            done = true
        }

        runCurrent()
        advanceTimeBy(8_000)
        runCurrent()
        assertFalse(done)
        assertEquals(5, polls)

        // present(9) first seen at 8 s; unchanged at 10 s and 12 s, settled at 14 s.
        advanceTimeBy(5_999)
        runCurrent()
        assertFalse(done)
        advanceTimeBy(1)
        runCurrent()
        assertTrue(done)
        assertEquals(8, polls)
    }
}
