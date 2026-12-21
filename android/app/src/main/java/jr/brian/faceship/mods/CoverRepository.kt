package jr.brian.faceship.mods

import android.content.Context
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.net.URL
import javax.inject.Inject
import javax.inject.Singleton
import javax.net.ssl.HttpsURLConnection
import jr.brian.faceship.browse.GbImages
import jr.brian.faceship.browse.NetworkStatus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Each installed mod's cover picture, from GameBanana, kept app side. Failures leave no cover. */
interface CoverRepository {

    /** The cover (a `file://` URL) of each of [mods] that has one; covers of other mods are deleted. */
    suspend fun covers(mods: List<String>): Map<String, String>

    /** Saves [imageUrl] as the cover of [folders], just installed from GameBanana mod [modId]. */
    suspend fun saveInstalled(folders: List<String>, modId: Long, imageUrl: String?)

    /**
     * Looks up, once each, those of [mods] with no cover: a GameBanana mod titled exactly as the
     * folder (case aside) gives its picture. The covers found.
     */
    suspend fun backfill(mods: List<String>): Map<String, String>

    /** The GameBanana mod id saved for each of [mods] that has one. */
    suspend fun gameBananaIds(mods: List<String>): Map<String, Long>

    /** No covers, for tests that don't look at them. */
    object None : CoverRepository {
        override suspend fun covers(mods: List<String>): Map<String, String> = emptyMap()
        override suspend fun gameBananaIds(mods: List<String>): Map<String, Long> = emptyMap()
        override suspend fun saveInstalled(folders: List<String>, modId: Long, imageUrl: String?) = Unit
        override suspend fun backfill(mods: List<String>): Map<String, String> = emptyMap()
    }
}

/** The bytes at [url] (GameBanana's image host only), or null. Blocking. */
fun interface CoverDownloader {
    fun download(url: String): ByteArray?
}

@Singleton
class GbCoverRepository internal constructor(
    private val store: CoverStore,
    private val gameBanana: GameBananaRepository,
    private val network: NetworkStatus,
    private val downloader: CoverDownloader,
) : CoverRepository {

    @Inject constructor(
        @ApplicationContext context: Context,
        gameBanana: GameBananaRepository,
        network: NetworkStatus,
    ) : this(CoverStore(File(context.filesDir, COVERS_DIR)), gameBanana, network, HttpsCoverDownloader)

    private val mutex = Mutex()

    override suspend fun covers(mods: List<String>): Map<String, String> = files {
        store.prune(mods)
        mods.mapNotNull { mod -> store.cover(mod)?.let { mod to it } }.toMap()
    }

    override suspend fun gameBananaIds(mods: List<String>): Map<String, Long> = files {
        mods.mapNotNull { mod -> store.modId(mod)?.let { mod to it } }.toMap()
    }

    override suspend fun saveInstalled(folders: List<String>, modId: Long, imageUrl: String?) {
        if (folders.isEmpty()) return
        val image = imageUrl?.let { fetch(it) }
        files { folders.forEach { store.save(it, modId, image) } }
    }

    override suspend fun backfill(mods: List<String>): Map<String, String> {
        if (!network.isOnline()) return emptyMap()
        val found = mutableMapOf<String, String>()
        for (mod in files { mods.filter(store::needsLookup) }) {
            if (mod.trim().length < MIN_QUERY) {
                files { store.save(mod, null, null) }
                continue
            }
            val page = gameBanana.search(query = mod.trim()).getOrNull()
            val match = page?.let { exactMatch(mod, it.mods) }
            val image = match?.thumbnailUrl?.let { fetch(it) }
            files {
                store.save(mod, match?.id, image)
                store.cover(mod)?.let { found[mod] = it }
            }
        }
        return found
    }

    private suspend fun fetch(url: String): ByteArray? =
        withContext(Dispatchers.IO) { runCatching { downloader.download(url) }.getOrNull() }

    private suspend fun <T> files(work: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { work() } }

    internal companion object {
        const val COVERS_DIR = "covers"

        // GameBanana's search needs three letters.
        const val MIN_QUERY = 3

        /** The result titled exactly [name] (case and outer spaces aside) that has a picture. */
        fun exactMatch(name: String, results: List<GbMod>): GbMod? = results.firstOrNull {
            it.thumbnailUrl != null && it.name.trim().equals(name.trim(), ignoreCase = true)
        }
    }
}

/** https on GameBanana's image host, no redirects, at most [MAX_BYTES]. */
private object HttpsCoverDownloader : CoverDownloader {
    private const val TIMEOUT_MS = 10_000
    private const val MAX_BYTES = 4 * 1024 * 1024

    override fun download(url: String): ByteArray? {
        val allowed = GbImages.allowed(url) ?: return null
        val connection = URL(allowed).openConnection() as HttpsURLConnection
        return try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            if (connection.responseCode != HttpsURLConnection.HTTP_OK) return null
            connection.inputStream.use { input ->
                val bytes = input.readAtMost(MAX_BYTES + 1)
                bytes.takeIf { it.isNotEmpty() && it.size <= MAX_BYTES }
            }
        } finally {
            connection.disconnect()
        }
    }

    private fun InputStream.readAtMost(limit: Int): ByteArray {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
        while (out.size() < limit) {
            val read = read(buffer, 0, minOf(buffer.size, limit - out.size()))
            if (read < 0) break
            out.write(buffer, 0, read)
        }
        return out.toByteArray()
    }
}
