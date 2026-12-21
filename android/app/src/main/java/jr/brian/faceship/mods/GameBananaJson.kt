package jr.brian.faceship.mods

import org.json.JSONArray
import org.json.JSONObject

/** Reads the Rust side's GameBanana answers ([FrontBridge.gbSearch] and the rest). */
internal object GameBananaJson {

    /** The answer as an object, or its `error` as a [ModBridgeException]. */
    fun answer(raw: String?): JSONObject {
        val json = runCatching { JSONObject(raw ?: throw ModBridgeException("no answer")) }
            .getOrElse { throw ModBridgeException("unreadable answer", it) }
        if (json.has(KEY_ERROR)) throw ModBridgeException(json.getString(KEY_ERROR))
        return json
    }

    fun page(raw: String?): GbPage {
        val json = answer(raw)
        return GbPage(
            mods = json.getJSONArray(KEY_MODS).objects().map(::mod),
            total = json.optLong(KEY_TOTAL),
            complete = json.optBoolean(KEY_COMPLETE, true),
        )
    }

    fun details(raw: String?): GbModDetails {
        val json = answer(raw)
        return GbModDetails(
            id = json.getLong(KEY_ID),
            name = json.text(KEY_NAME),
            author = json.text(KEY_AUTHOR),
            category = json.text(KEY_CATEGORY),
            version = json.text(KEY_VERSION),
            summary = json.text(KEY_SUMMARY),
            description = json.text(KEY_DESCRIPTION),
            downloads = json.optLong(KEY_DOWNLOADS),
            likes = json.optLong(KEY_LIKES),
            views = json.optLong(KEY_VIEWS),
            updatedEpochSeconds = json.optLong(KEY_UPDATED),
            screenshots = json.array(KEY_SCREENSHOTS).objects().map {
                GbScreenshot(it.text(KEY_SMALL), it.text(KEY_LARGE), it.text(KEY_CAPTION))
            },
            files = json.array(KEY_FILES).objects().map(::file),
            elsewhere = json.array(KEY_ELSEWHERE).let { a -> List(a.length()) { a.getString(it) } },
            pageUrl = json.text(KEY_PAGE_URL),
        )
    }

    fun categories(raw: String?): List<GbCategory> =
        answer(raw).array(KEY_CATEGORIES).objects().map {
            GbCategory(id = it.getLong(KEY_ID), name = it.text(KEY_NAME), modCount = it.optLong(KEY_COUNT))
        }

    fun fileContents(raw: String?): GbFileContents {
        val json = answer(raw)
        if (!json.has(KEY_RIIVOLUTION)) throw ModBridgeException("no $KEY_RIIVOLUTION in the answer")
        return when {
            json.isNull(KEY_RIIVOLUTION) -> GbFileContents.Unknown
            json.getBoolean(KEY_RIIVOLUTION) -> GbFileContents.Riivolution
            else -> GbFileContents.NotRiivolution
        }
    }

    fun downloadedPath(raw: String?): String = answer(raw).getString(KEY_PATH)

    /** Bytes done and in all. */
    fun progress(raw: String?): Pair<Long, Long> =
        answer(raw).let { it.optLong(KEY_DONE) to it.optLong(KEY_TOTAL) }

    private fun mod(json: JSONObject) = GbMod(
        id = json.getLong(KEY_ID),
        name = json.text(KEY_NAME),
        author = json.text(KEY_AUTHOR),
        category = json.text(KEY_CATEGORY),
        version = json.text(KEY_VERSION),
        thumbnailUrl = json.textOrNull(KEY_THUMBNAIL),
        likes = json.optLong(KEY_LIKES),
        views = json.optLong(KEY_VIEWS),
        updatedEpochSeconds = json.optLong(KEY_UPDATED),
    )

    private fun file(json: JSONObject): GbFile {
        val blocker = GbFileBlocker.fromKey(json.textOrNull(KEY_BLOCKER))
        return GbFile(
            id = json.getLong(KEY_ID),
            name = json.text(KEY_NAME),
            sizeBytes = json.optLong(KEY_SIZE),
            md5 = json.text(KEY_MD5),
            format = GbArchiveFormat.fromKey(json.textOrNull(KEY_FORMAT)),
            description = json.text(KEY_DESCRIPTION),
            downloads = json.optLong(KEY_DOWNLOADS),
            installable = json.optBoolean(KEY_INSTALLABLE) && blocker == null,
            blocker = blocker,
        )
    }

    // org.json's optString answers "null" for a JSON null.
    private fun JSONObject.textOrNull(key: String): String? =
        if (isNull(key)) null else getString(key)

    private fun JSONObject.text(key: String): String = textOrNull(key).orEmpty()

    private fun JSONObject.array(key: String): JSONArray = optJSONArray(key) ?: JSONArray()

    private fun JSONArray.objects(): List<JSONObject> = List(length()) { getJSONObject(it) }

    private const val KEY_ERROR = "error"
    private const val KEY_MODS = "mods"
    private const val KEY_TOTAL = "total"
    private const val KEY_COMPLETE = "complete"
    private const val KEY_ID = "id"
    private const val KEY_NAME = "name"
    private const val KEY_AUTHOR = "author"
    private const val KEY_CATEGORY = "category"
    private const val KEY_VERSION = "version"
    private const val KEY_THUMBNAIL = "thumbnail"
    private const val KEY_LIKES = "likes"
    private const val KEY_VIEWS = "views"
    private const val KEY_DOWNLOADS = "downloads"
    private const val KEY_UPDATED = "updated"
    private const val KEY_SUMMARY = "summary"
    private const val KEY_DESCRIPTION = "description"
    private const val KEY_SCREENSHOTS = "screenshots"
    private const val KEY_SMALL = "small"
    private const val KEY_LARGE = "large"
    private const val KEY_CAPTION = "caption"
    private const val KEY_FILES = "files"
    private const val KEY_ELSEWHERE = "elsewhere"
    private const val KEY_PAGE_URL = "pageUrl"
    private const val KEY_SIZE = "size"
    private const val KEY_MD5 = "md5"
    private const val KEY_FORMAT = "format"
    private const val KEY_INSTALLABLE = "installable"
    private const val KEY_BLOCKER = "blocker"
    private const val KEY_PATH = "path"
    private const val KEY_DONE = "done"
    private const val KEY_CATEGORIES = "categories"
    private const val KEY_COUNT = "count"
    private const val KEY_RIIVOLUTION = "riivolution"
}
