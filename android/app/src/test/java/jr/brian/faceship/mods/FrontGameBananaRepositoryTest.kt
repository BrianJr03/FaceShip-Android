package jr.brian.faceship.mods

import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import jr.brian.faceship.home.FakeModRepository
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FrontGameBananaRepositoryTest {

    private class FakeBridge(private val zip: File? = null) : GameBananaBridge {
        val downloadStarted = CountDownLatch(1)
        val cancelled = CountDownLatch(1)
        var blockUntilCancelled = false
        val downloads = mutableListOf<Pair<Long, Long>>()

        var lastCategory = -1L

        override fun search(query: String, page: Int, newest: Boolean, categoryId: Long): String? {
            lastCategory = categoryId
            return GameBananaJsonTest.PAGE
        }

        override fun categories(): String? =
            """{"categories": [{"id": 6866, "name": "Maps", "count": 18}, {"id": 11339, "name": "Skins", "count": 6}]}"""
        override fun details(modId: Long): String? = """{"error": "no such mod"}"""

        /** The answer for each file id. */
        val lists = mutableMapOf<Long, String?>()

        override fun riivolution(fileId: Long): String? = lists[fileId]

        override fun download(jobId: Long, modId: Long, fileId: Long): String? {
            downloads += modId to fileId
            downloadStarted.countDown()
            if (blockUntilCancelled) {
                cancelled.await(5, TimeUnit.SECONDS)
                return """{"error": "the install was cancelled"}"""
            }
            return """{"path": "${zip!!.path}"}"""
        }

        override fun progress(jobId: Long): String? = """{"done": 0, "total": 0}"""

        override fun cancel(jobId: Long) = cancelled.countDown()
    }

    private val zipFile = GbFile(
        id = 7, name = "s.zip", sizeBytes = 100, md5 = "abc", format = GbArchiveFormat.ZIP,
        description = "", downloads = 0, installable = true, blocker = null,
    )

    @Test
    fun searchAndDetailsAnswerResults() = runBlocking {
        val repository = FrontGameBananaRepository(FakeBridge(), FakeModRepository())
        assertEquals(2, repository.search("luigi").getOrThrow().mods.size)
        val failed = repository.details(9).exceptionOrNull()
        assertTrue(failed is ModBridgeException)
        assertEquals("no such mod", failed?.message)
    }

    @Test
    fun aFileListSaysRiivolutionNotRiivolutionOrUnknownAndFailsAsAResult() = runBlocking {
        val bridge = FakeBridge().apply {
            lists[1] = """{"riivolution": true}"""
            lists[2] = """{"riivolution": false}"""
            lists[3] = """{"riivolution": null}"""
            lists[4] = """{"error": "GameBanana: http status: 404"}"""
            lists[5] = """{}"""
            lists[6] = null
        }
        val repository = FrontGameBananaRepository(bridge, FakeModRepository())
        assertEquals(GbFileContents.Riivolution, repository.fileContents(1).getOrThrow())
        assertEquals(GbFileContents.NotRiivolution, repository.fileContents(2).getOrThrow())
        assertEquals(GbFileContents.Unknown, repository.fileContents(3).getOrThrow())
        for (failing in 4L..6L) {
            assertTrue(repository.fileContents(failing).exceptionOrNull() is ModBridgeException)
        }
    }

    @Test
    fun categoriesAreReadAndACategoryIsPassedOnAsZeroWhenNone() = runBlocking {
        val bridge = FakeBridge()
        val repository = FrontGameBananaRepository(bridge, FakeModRepository())
        assertEquals(
            listOf(GbCategory(6866, "Maps", 18), GbCategory(11339, "Skins", 6)),
            repository.categories().getOrThrow(),
        )
        repository.search("", categoryId = 11339)
        assertEquals(11339L, bridge.lastCategory)
        repository.search("")
        assertEquals(0L, bridge.lastCategory)
    }

    @Test
    fun aZipIsDownloadedInstalledAndRemoved() = runBlocking {
        val zip = File.createTempFile("gamebanana", ".zip")
        val mods = FakeModRepository().apply { installResult = Result.success(listOf("Starshine")) }
        val bridge = FakeBridge(zip)
        val states = FrontGameBananaRepository(bridge, mods).install(9, zipFile, "Starshine").toList()
        assertEquals(GbInstallState.Downloading(0, 100), states.first())
        assertEquals(GbInstallState.Installing, states[states.size - 2])
        assertEquals(GbInstallState.Installed(listOf("Starshine")), states.last())
        assertEquals(listOf(9L to 7L), bridge.downloads)
        assertEquals(listOf("Starshine"), mods.folders)
        assertFalse(zip.exists())
    }

    @Test
    fun aFileThatIsNotInstallableIsNotDownloaded() = runBlocking {
        val bridge = FakeBridge()
        val rar = zipFile.copy(name = "s.rar", installable = false, blocker = GbFileBlocker.RAR)
        val state = FrontGameBananaRepository(bridge, FakeModRepository()).install(9, rar, "x").first()
        assertTrue(state is GbInstallState.Failed)
        assertTrue(bridge.downloads.isEmpty())
    }

    @Test
    fun cancellingTheCollectionCancelsTheDownload() = runBlocking {
        val bridge = FakeBridge().apply { blockUntilCancelled = true }
        val repository = FrontGameBananaRepository(bridge, FakeModRepository())
        // first() cancels the flow after the first state, mid download.
        withTimeout(5_000) {
            val first = repository.install(9, zipFile, "x").first {
                bridge.downloadStarted.await(5, TimeUnit.SECONDS)
            }
            assertEquals(GbInstallState.Downloading(0, 100), first)
        }
        assertTrue(bridge.cancelled.await(5, TimeUnit.SECONDS))
    }
}
