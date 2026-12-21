package jr.brian.faceship.mods

import java.io.File
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class GbCoverRepositoryTest {

    @get:Rule
    val temp = TemporaryFolder()

    private val gameBanana = SearchOnly()
    private val downloads = mutableListOf<String>()
    private var online = true
    private val store by lazy { CoverStore(File(temp.root, "covers")) }
    private val covers by lazy {
        GbCoverRepository(store, gameBanana, { online }) { url -> downloads += url; IMAGE }
    }

    @Test
    fun `only an exact title, case aside, is a match`() {
        val results = listOf(
            mod(1, "Kaizo Mario Galaxy 2 Remix", THUMB),
            mod(2, "kaizo mario galaxy 2", null),
            mod(3, " KAIZO Mario Galaxy 2 ", THUMB),
        )

        assertEquals(3L, GbCoverRepository.exactMatch("Kaizo Mario Galaxy 2", results)?.id)
        assertNull(GbCoverRepository.exactMatch("Kaizo Mario", results))
    }

    @Test
    fun `backfill saves the exact match's picture and the id`() = runTest {
        gameBanana.results = listOf(mod(7, "Kaizo Mario Galaxy 2", THUMB))

        val found = covers.backfill(listOf("Kaizo Mario Galaxy 2"))

        assertEquals(listOf(THUMB), downloads)
        assertEquals(store.cover("Kaizo Mario Galaxy 2"), found["Kaizo Mario Galaxy 2"])
        assertEquals(7L, store.modId("Kaizo Mario Galaxy 2"))
    }

    @Test
    fun `a mod with no match is looked up once`() = runTest {
        gameBanana.results = listOf(mod(7, "Something else", THUMB))

        assertTrue(covers.backfill(listOf("My mod")).isEmpty())
        covers.backfill(listOf("My mod"))

        assertEquals(listOf("My mod"), gameBanana.queries)
        assertTrue(downloads.isEmpty())
    }

    @Test
    fun `offline, nothing is looked up or marked`() = runTest {
        online = false

        covers.backfill(listOf("My mod"))

        assertTrue(gameBanana.queries.isEmpty())
        assertTrue(store.needsLookup("My mod"))
    }

    @Test
    fun `a mod with a cover from its install is not looked up`() = runTest {
        covers.saveInstalled(listOf("Kaizo"), 9, THUMB)

        covers.backfill(listOf("Kaizo"))

        assertTrue(gameBanana.queries.isEmpty())
        assertEquals(mapOf("Kaizo" to store.cover("Kaizo")), covers.covers(listOf("Kaizo")))
    }

    @Test
    fun `the GameBanana id of each mod that has one`() = runTest {
        covers.saveInstalled(listOf("Kaizo"), 9, THUMB)
        gameBanana.results = emptyList()
        covers.backfill(listOf("My mod"))

        assertEquals(mapOf("Kaizo" to 9L), covers.gameBananaIds(listOf("Kaizo", "My mod", "Never seen")))
    }

    private class SearchOnly : GameBananaRepository {
        var results = emptyList<GbMod>()
        val queries = mutableListOf<String>()

        override suspend fun search(query: String, page: Int, sort: GbSort, categoryId: Long?): Result<GbPage> {
            queries += query
            return Result.success(GbPage(results, results.size.toLong(), complete = true))
        }

        override suspend fun categories(): Result<List<GbCategory>> = Result.success(emptyList())

        override suspend fun details(modId: Long): Result<GbModDetails> = Result.failure(ModBridgeException("unused"))

        override suspend fun fileContents(fileId: Long): Result<GbFileContents> = Result.failure(ModBridgeException("unused"))

        override fun install(modId: Long, file: GbFile, displayName: String, update: String?): Flow<GbInstallState> = emptyFlow()
    }

    private companion object {
        const val THUMB = "https://images.gamebanana.com/img/ss/mods/530-90_a.jpg"
        val IMAGE = byteArrayOf(1, 2, 3)

        fun mod(id: Long, name: String, thumbnail: String?) = GbMod(id, name, "author", "Maps", "1", thumbnail, 0, 0, 0)
    }
}
