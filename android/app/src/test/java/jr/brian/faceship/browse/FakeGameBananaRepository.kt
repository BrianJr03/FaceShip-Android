package jr.brian.faceship.browse

import jr.brian.faceship.mods.GameBananaRepository
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbCategory
import jr.brian.faceship.mods.GbFile
import jr.brian.faceship.mods.GbFileBlocker
import jr.brian.faceship.mods.GbFileContents
import jr.brian.faceship.mods.GbInstallState
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.mods.GbModDetails
import jr.brian.faceship.mods.GbPage
import jr.brian.faceship.mods.GbScreenshot
import jr.brian.faceship.mods.GbSort
import jr.brian.faceship.mods.ModBridgeException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.consumeAsFlow
import kotlinx.coroutines.flow.onCompletion

/**
 * Pages of [pageSize] mods out of [total]; [failSearchPages] fail. Installs send whatever the test
 * puts in [installSteps], and [installCanceled] says whether the collection was cancelled.
 */
class FakeGameBananaRepository(
    var total: Int = 25,
    private val pageSize: Int = 10,
) : GameBananaRepository {

    val searches = mutableListOf<Pair<String, Int>>()
    val sorts = mutableListOf<GbSort>()
    var failSearchPages = mutableSetOf<Int>()
    var failDetails = false
    var installSteps = Channel<GbInstallState>(Channel.UNLIMITED)
    var installCanceled = false
    var installs = 0

    var detailsCalls = 0

    val searchedCategories = mutableListOf<Long?>()
    var categories = listOf(GbCategory(MAPS_ID, "Maps", 18), GbCategory(SKINS_ID, "Skins", 6))
    var failCategories = false
    var categoriesCalls = 0

    override suspend fun search(query: String, page: Int, sort: GbSort, categoryId: Long?): Result<GbPage> {
        searches += query to page
        sorts += sort
        searchedCategories += categoryId
        if (page in failSearchPages) return Result.failure(ModBridgeException("server said no"))
        val from = (page - 1) * pageSize
        val ids = (from until minOf(from + pageSize, total)).map { it.toLong() }
        return Result.success(GbPage(ids.map { mod(it) }, total.toLong(), complete = from + pageSize >= total))
    }

    override suspend fun categories(): Result<List<GbCategory>> {
        categoriesCalls++
        return if (failCategories) Result.failure(ModBridgeException("no categories")) else Result.success(categories)
    }

    /** Every page's pictures, so a test can change a mod's cover between asks. */
    var screenshots = emptyList<GbScreenshot>()

    /** Mods whose every file is blocked (a rar only). */
    val blockedMods = mutableSetOf<Long>()

    /** Each mod gets one zip of its own, [fileOf] its id, instead of the shared [ZIP_ID]. */
    var filePerMod = false

    /** Every page's files in place of the rar and zip, when set. */
    var files: List<GbFile>? = null

    val detailsAsked = mutableListOf<Long>()

    override suspend fun details(modId: Long): Result<GbModDetails> {
        detailsCalls++
        detailsAsked += modId
        if (failDetails) return Result.failure(ModBridgeException("no page"))
        val details = detailsOf(modId).copy(screenshots = screenshots).let { page -> files?.let { page.copy(files = it) } ?: page }
        if (filePerMod) return Result.success(details.copy(files = listOf(file(fileOf(modId), GbArchiveFormat.ZIP, null))))
        return Result.success(if (modId in blockedMods) details.copy(files = details.files.take(1)) else details)
    }

    /** What each file's list says; Unknown for any other. A file in [failContents] fails. */
    val contents = mutableMapOf<Long, GbFileContents>()
    val failContents = mutableSetOf<Long>()
    val contentsAsked = mutableListOf<Long>()

    /** While set, the list answer waits for it (a slow GameBanana). */
    var contentsGate: CompletableDeferred<Unit>? = null

    override suspend fun fileContents(fileId: Long): Result<GbFileContents> {
        contentsAsked += fileId
        contentsGate?.await()
        if (fileId in failContents) return Result.failure(ModBridgeException("no list"))
        return Result.success(contents[fileId] ?: GbFileContents.Unknown)
    }

    /** The `update` of each install. */
    val updates = mutableListOf<String?>()

    override fun install(modId: Long, file: GbFile, displayName: String, update: String?): Flow<GbInstallState> {
        installs++
        updates += update
        return installSteps.consumeAsFlow().onCompletion { if (it != null) installCanceled = true }
    }

    companion object {
        const val ZIP_ID = 100L
        const val RAR_ID = 101L
        const val MAPS_ID = 6866L
        const val SKINS_ID = 11339L

        /** The zip of mod [modId] with [filePerMod]. */
        fun fileOf(modId: Long): Long = FILE_PER_MOD_BASE + modId

        private const val FILE_PER_MOD_BASE = 10_000L

        fun mod(id: Long) = GbMod(id, "mod $id", "author", "Textures", "1", null, 0, 0, 0)

        fun detailsOf(id: Long) = GbModDetails(
            id = id,
            name = "mod $id",
            author = "author",
            category = "Textures",
            version = "1",
            summary = "",
            description = "",
            downloads = 0,
            likes = 0,
            views = 0,
            updatedEpochSeconds = 0,
            screenshots = emptyList(),
            files = listOf(
                file(RAR_ID, GbArchiveFormat.RAR, GbFileBlocker.ARCHIVED),
                file(ZIP_ID, GbArchiveFormat.ZIP, null),
            ),
            elsewhere = emptyList(),
            pageUrl = "",
        )

        fun file(id: Long, format: GbArchiveFormat, blocker: GbFileBlocker?) =
            GbFile(id, "file$id", 1000, "", format, "", 0, installable = blocker == null, blocker = blocker)
    }
}
