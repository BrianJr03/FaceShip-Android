package jr.brian.faceship.mods

import java.io.File
import java.util.concurrent.atomic.AtomicLong
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Installs go through [ModRepository.installArchive], so they queue with the other mod writes. */
@Singleton
class FrontGameBananaRepository @Inject constructor(
    private val bridge: GameBananaBridge,
    private val modRepository: ModRepository,
) : GameBananaRepository {

    private val nextJob = AtomicLong()

    override suspend fun search(query: String, page: Int, sort: GbSort, categoryId: Long?): Result<GbPage> = io {
        GameBananaJson.page(bridge.search(query, page, newest = sort == GbSort.Newest, categoryId = categoryId ?: 0))
    }

    override suspend fun categories(): Result<List<GbCategory>> = io {
        GameBananaJson.categories(bridge.categories())
    }

    override suspend fun details(modId: Long): Result<GbModDetails> = io {
        GameBananaJson.details(bridge.details(modId))
    }

    override suspend fun fileContents(fileId: Long): Result<GbFileContents> = io {
        GameBananaJson.fileContents(bridge.riivolution(fileId))
    }

    override fun install(modId: Long, file: GbFile, displayName: String, update: String?): Flow<GbInstallState> =
        channelFlow {
            if (!file.installable) {
                send(GbInstallState.Failed(ModBridgeException("${file.name} cannot be installed here")))
                return@channelFlow
            }
            val jobId = nextJob.incrementAndGet()
            send(GbInstallState.Downloading(0, file.sizeBytes))
            val poller = launch {
                while (isActive) {
                    delay(PROGRESS_INTERVAL_MS)
                    runCatching { GameBananaJson.progress(bridge.progress(jobId)) }
                        .onSuccess { (done, total) ->
                            if (done > 0) send(GbInstallState.Downloading(done, total.takeIf { it > 0 } ?: file.sizeBytes))
                        }
                }
            }
            val downloaded = try {
                download(jobId, modId, file.id)
            } finally {
                poller.cancel()
            }
            downloaded.fold(
                onSuccess = { path ->
                    val archive = File(path)
                    try {
                        send(GbInstallState.Installing)
                        val installed = modRepository.installArchive(archive, displayName, update)
                        send(installed.fold({ GbInstallState.Installed(it) }, { GbInstallState.Failed(it) }))
                    } finally {
                        archive.delete()
                    }
                },
                onFailure = { send(GbInstallState.Failed(it)) },
            )
        }.flowOn(Dispatchers.IO)

    /**
     * The blocking download, on its own IO thread so that a cancelled collector is answered at
     * once: the Rust side is told to stop and returns at its next read.
     */
    private suspend fun download(jobId: Long, modId: Long, fileId: Long): Result<String> = coroutineScope {
        val call = async(Dispatchers.IO) {
            runCatching { GameBananaJson.downloadedPath(bridge.download(jobId, modId, fileId)) }
        }
        try {
            call.await()
        } catch (e: CancellationException) {
            bridge.cancel(jobId)
            throw e
        }
    }

    private suspend fun <T> io(work: () -> T): Result<T> = withContext(Dispatchers.IO) { runCatching(work) }

    private companion object {
        const val PROGRESS_INTERVAL_MS = 250L
    }
}
