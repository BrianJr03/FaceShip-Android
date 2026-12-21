package jr.brian.faceship.disc

import java.io.File
import java.io.IOException
import java.nio.file.Files
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Staging, the rename to extracted/, free space and the answers, against a fake extractor. */
class DiscExtractionTest {

    private val home: File = Files.createTempDirectory("disc-extraction").toFile()
    private val extracted = File(home, DiscExtraction.GAME_FILES)
    private val staging = File(home, DiscExtraction.STAGING)

    @After
    fun tearDown() {
        home.deleteRecursively()
    }

    /** Writes a made-up extraction (no game data) and answers as disc.rs does. */
    private class FakeExtractor : DiscExtractor {
        var info = """{"gameId":"SB4E01","needsKey":false,"bytes":1000}"""
        var answer: String? = """{"files":2,"bytes":20}"""
        var writeMarker = true
        var started: CompletableDeferred<Unit>? = null
        var release: CompletableDeferred<Unit>? = null
        var cancelled = false
        val fds = mutableListOf<Int>()
        val keys = mutableListOf<ByteArray?>()

        override fun inspect(fd: Int, key: ByteArray?): String {
            fds += fd
            keys += key
            return info
        }

        override fun extract(jobId: Long, fd: Int, key: ByteArray?, outDir: String): String? {
            fds += fd
            val out = File(outDir)
            File(out, "files").mkdirs()
            File(out, "files/a.bin").writeText("made up")
            started?.complete(Unit)
            release?.let { gate -> runBlocking { gate.await() } }
            if (cancelled) return """{"error":"stopped","problem":"stopped"}"""
            if (writeMarker) {
                File(out, "sys").mkdirs()
                File(out, DiscExtraction.GAME_MARKER).writeText("dol")
            }
            return answer
        }

        override fun progress(jobId: Long): String = """{"done":1,"total":2}"""

        override fun cancel(jobId: Long) {
            cancelled = true
            release?.complete(Unit)
        }
    }

    private val fake = FakeExtractor()
    private var nextFd = 40

    private fun extraction(free: Long = Long.MAX_VALUE) =
        DiscExtraction(home = { home }, extractor = fake, freeBytes = { free }, io = Dispatchers.IO, pollMillis = 5)

    private val opener = ImageOpener { nextFd++ }

    @Test
    fun a_whole_extraction_is_renamed_to_the_game_files_folder() = runBlocking {
        val seen = mutableListOf<ExtractProgress>()
        val result = extraction().extract(opener, null) { seen += it }
        assertTrue(result.isSuccess)
        assertTrue(File(extracted, DiscExtraction.GAME_MARKER).isFile)
        assertTrue(File(extracted, "files/a.bin").isFile)
        assertFalse("no staging folder left", staging.exists())
        assertEquals(ExtractProgress(2, 2), seen.last())
        assertEquals("a fresh descriptor for each call", listOf(40, 41), fake.fds)
    }

    @Test
    fun a_half_folder_already_there_is_replaced_and_a_whole_one_kept() = runBlocking {
        File(extracted, "files").mkdirs()
        File(extracted, "files/partial.bin").writeText("copied part way")
        assertTrue(extraction().extract(opener, null) {}.isSuccess)
        assertFalse(File(extracted, "files/partial.bin").exists())

        File(extracted, DiscExtraction.GAME_MARKER).writeText("theirs")
        assertTrue(extraction().extract(opener, null) {}.isSuccess)
        assertEquals("theirs", File(extracted, DiscExtraction.GAME_MARKER).readText())
        assertFalse(staging.exists())
    }

    @Test
    fun not_enough_space_stops_before_anything_is_written() = runBlocking {
        val result = extraction(free = 500).extract(opener, null) {}
        val problem = (result.exceptionOrNull() as DiscExtractException).problem
        assertEquals(DiscProblem.NoSpace(1000 + DiscExtraction.SPACE_MARGIN_BYTES, 500), problem)
        assertEquals("only inspected", 1, fake.fds.size)
        assertFalse(staging.exists() || extracted.exists())
    }

    @Test
    fun the_rust_sides_problems_come_back_as_their_own_kind() = runBlocking {
        val cases = mapOf(
            "not_a_disc" to DiscProblem.NotADisc,
            "other_game" to DiscProblem.OtherGame,
            "other_version" to DiscProblem.OtherVersion,
            "key_needed" to DiscProblem.KeyNeeded,
            "bad_key_file" to DiscProblem.BadKeyFile,
            "wrong_key" to DiscProblem.WrongKey,
            "io" to DiscProblem.Failed,
        )
        for ((key, problem) in cases) {
            fake.info = """{"error":"why","problem":"$key"}"""
            val result = extraction().extract(opener, byteArrayOf(1)) {}
            assertEquals(key, problem, (result.exceptionOrNull() as DiscExtractException).problem)
        }
        assertFalse(staging.exists() || extracted.exists())
    }

    @Test
    fun an_image_that_needs_the_key_is_not_extracted_without_it() = runBlocking {
        fake.info = """{"gameId":"SB4P01","needsKey":true,"bytes":null}"""
        val info = extraction().inspect(opener, null).getOrThrow()
        assertEquals(DiscInfo("SB4P01", needsKey = true, bytes = null), info)
        val result = extraction().extract(opener, null) {}
        assertEquals(DiscProblem.KeyNeeded, (result.exceptionOrNull() as DiscExtractException).problem)
    }

    @Test
    fun an_extraction_that_fails_part_way_leaves_no_folder() = runBlocking {
        fake.writeMarker = false
        fake.answer = """{"error":"Input/output error","problem":"io"}"""
        val result = extraction().extract(opener, null) {}
        assertEquals(DiscProblem.Failed, (result.exceptionOrNull() as DiscExtractException).problem)
        assertFalse(staging.exists() || extracted.exists())
    }

    @Test
    fun an_image_that_cant_be_opened_says_so() = runBlocking {
        val result = extraction().inspect({ throw IOException("gone") }, null)
        assertEquals(DiscProblem.CantRead, (result.exceptionOrNull() as DiscExtractException).problem)
    }

    @Test
    fun cancel_stops_the_extractor_and_clears_the_staging_folder() = runBlocking {
        fake.started = CompletableDeferred()
        fake.release = CompletableDeferred()
        val running = async(Dispatchers.IO) { extraction().extract(opener, null) {} }
        withTimeout(5_000) { fake.started!!.await() }
        assertTrue(staging.exists())
        running.cancel()
        withTimeout(5_000) { runCatching { running.await() } }
        assertTrue(fake.cancelled)
        assertFalse(staging.exists() || extracted.exists())
    }

    @Test
    fun leftovers_of_a_cut_off_extraction_are_cleared() = runBlocking {
        File(staging, "sys").mkdirs()
        extraction().clearLeftovers()
        assertFalse(staging.exists())
    }
}
