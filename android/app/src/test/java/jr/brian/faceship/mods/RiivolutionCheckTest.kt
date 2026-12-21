package jr.brian.faceship.mods

import jr.brian.faceship.browse.FakeGameBananaRepository
import jr.brian.faceship.browse.FakeGameBananaRepository.Companion.fileOf
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class RiivolutionCheckTest {

    private val repository = FakeGameBananaRepository().apply { filePerMod = true }

    @Test
    fun `a mod is what its main file's list says`() = runTest {
        repository.contents[fileOf(1)] = GbFileContents.Riivolution
        repository.contents[fileOf(2)] = GbFileContents.NotRiivolution
        val check = RiivolutionCheck(repository)

        assertEquals(GbFileContents.Riivolution, check.check(1).getOrThrow())
        assertEquals(GbFileContents.NotRiivolution, check.check(2).getOrThrow())
        assertEquals(GbFileContents.Unknown, check.check(3).getOrThrow())
    }

    @Test
    fun `the main file is the first that installs and the next is read only when it is not one`() = runTest {
        repository.filePerMod = false
        repository.contents[FakeGameBananaRepository.ZIP_ID] = GbFileContents.NotRiivolution
        val check = RiivolutionCheck(repository)

        assertEquals(GbFileContents.NotRiivolution, check.check(1).getOrThrow())
        // The rar before it does not install here, so only the zip is read.
        assertEquals(listOf(FakeGameBananaRepository.ZIP_ID), repository.contentsAsked)
    }

    @Test
    fun `with no file that installs the first file is read`() = runTest {
        repository.filePerMod = false
        repository.blockedMods += 1L
        repository.contents[FakeGameBananaRepository.RAR_ID] = GbFileContents.Riivolution
        val check = RiivolutionCheck(repository)

        assertEquals(GbFileContents.Riivolution, check.check(1).getOrThrow())
        assertEquals(listOf(FakeGameBananaRepository.RAR_ID), repository.contentsAsked)
    }

    @Test
    fun `the main file is the most downloaded, not the first listed`() = runTest {
        val old = GbFile(1, "old.rar", 88, "", GbArchiveFormat.RAR, "", 687, installable = true, blocker = null)
        val full = old.copy(id = 2, name = "full.zip", sizeBytes = 439, format = GbArchiveFormat.ZIP, downloads = 2257)
        repository.filePerMod = false
        repository.files = listOf(old, full)
        repository.contents[full.id] = GbFileContents.Riivolution

        assertEquals(GbFileContents.Riivolution, RiivolutionCheck(repository).check(1).getOrThrow())
        assertEquals(listOf(full.id), repository.contentsAsked)
    }

    @Test
    fun `answers are kept for the session and failures are not`() = runTest {
        repository.failContents += fileOf(2)
        val check = RiivolutionCheck(repository)

        check.check(1)
        check.check(1)
        assertTrue(check.check(2).isFailure)
        assertNull(check.known(2))
        repository.failContents.clear()
        check.check(2)

        assertEquals(listOf(1L, 2L, 2L), repository.detailsAsked)
        assertEquals(GbFileContents.Unknown, check.known(1))
        assertEquals(GbFileContents.Unknown, check.known(2))
    }

    @Test
    fun `a failed page is a failure`() = runTest {
        repository.failDetails = true

        assertTrue(RiivolutionCheck(repository).check(1).isFailure)
        assertTrue(repository.contentsAsked.isEmpty())
    }

    @Test
    fun `at most three asks run at once`() = runTest {
        val gated = Gated(repository)
        val check = RiivolutionCheck(gated)
        val jobs = (1L..10L).map { id -> launch { check.check(id) } }
        advanceUntilIdle()

        assertEquals(RiivolutionCheck.MAX_REQUESTS, gated.inFlight)
        gated.gate.complete(Unit)
        jobs.forEach { it.join() }

        assertEquals(RiivolutionCheck.MAX_REQUESTS, gated.most)
        assertEquals(10, repository.detailsAsked.size)
        assertEquals(10, repository.contentsAsked.size)
    }

    /** Holds every ask until [gate] opens, counting how many wait at once. */
    private class Gated(private val inner: GameBananaRepository) : GameBananaRepository by inner {
        val gate = CompletableDeferred<Unit>()
        var inFlight = 0
        var most = 0

        override suspend fun details(modId: Long): Result<GbModDetails> = held { inner.details(modId) }

        override suspend fun fileContents(fileId: Long): Result<GbFileContents> = held { inner.fileContents(fileId) }

        private suspend fun <T> held(ask: suspend () -> T): T {
            inFlight++
            most = maxOf(most, inFlight)
            gate.await()
            inFlight--
            return ask()
        }
    }
}
