package jr.brian.faceship.mods

import android.content.Context
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton

/**
 * The blocking GameBanana calls of [FrontBridge], each answering JSON. Apart from the
 * repository so it can be tested without the native library.
 */
interface GameBananaBridge {
    /** [categoryId] 0 for every category. */
    fun search(query: String, page: Int, newest: Boolean, categoryId: Long): String?
    fun categories(): String?
    fun details(modId: Long): String?

    /** `{"riivolution": true | false | null}` from the list of what file [fileId] holds. */
    fun riivolution(fileId: Long): String?

    /** Downloads into the app's own download folder. */
    fun download(jobId: Long, modId: Long, fileId: Long): String?
    fun progress(jobId: Long): String?
    fun cancel(jobId: Long)
}

@Singleton
class FrontGameBananaBridge @Inject constructor(
    @param:ApplicationContext private val context: Context,
) : GameBananaBridge {

    private val downloads: File
        get() = File(context.cacheDir, DOWNLOAD_DIR)

    override fun search(query: String, page: Int, newest: Boolean, categoryId: Long): String? =
        FrontBridge.gbSearch(query, page, newest, categoryId)

    override fun categories(): String? = FrontBridge.gbCategories()

    override fun details(modId: Long): String? = FrontBridge.gbDetails(modId)

    override fun riivolution(fileId: Long): String? = FrontBridge.gbRiivolution(fileId)

    override fun download(jobId: Long, modId: Long, fileId: Long): String? =
        FrontBridge.gbDownload(jobId, modId, fileId, downloads.path)

    override fun progress(jobId: Long): String? = FrontBridge.gbProgress(jobId)

    override fun cancel(jobId: Long) = FrontBridge.gbCancel(jobId)

    private companion object {
        const val DOWNLOAD_DIR = "gamebanana"
    }
}
