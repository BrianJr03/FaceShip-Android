package jr.brian.faceship.mods

import java.util.concurrent.ConcurrentHashMap
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit

/**
 * Whether a GameBanana mod is a Riivolution mod, for Discover's Riivolution only filter. GameBanana's
 * lists give no file ids, so each mod costs its page, then the list of its main file (the first
 * that installs here, as the deck's Install picks it; the first file when none does). The next one
 * is read only when that one is no Riivolution mod, up to [FILES_CHECKED]. Answers are kept for the
 * session, failures are not; at most [maxRequests] asks to GameBanana run at once, across callers.
 */
@Singleton
class RiivolutionCheck internal constructor(
    private val repository: GameBananaRepository,
    maxRequests: Int,
) {

    @Inject
    constructor(repository: GameBananaRepository) : this(repository, MAX_REQUESTS)

    private val permits = Semaphore(maxRequests)
    private val mods = ConcurrentHashMap<Long, GbFileContents>()
    private val files = ConcurrentHashMap<Long, GbFileContents>()

    /** The answer for [modId] already had this session, else null. */
    fun known(modId: Long): GbFileContents? = mods[modId]

    /**
     * [GbFileContents.NotRiivolution] when every file read shows none, [GbFileContents.Riivolution]
     * when one does, else [GbFileContents.Unknown] (GameBanana listed nothing, or the mod has no files).
     */
    suspend fun check(modId: Long): Result<GbFileContents> {
        mods[modId]?.let { return Result.success(it) }
        val details = permits.withPermit { repository.details(modId) }.getOrElse { return Result.failure(it) }
        val candidates = details.files.filter { it.installable }.ifEmpty { details.files }.take(FILES_CHECKED)
        var answer = if (candidates.isEmpty()) GbFileContents.Unknown else GbFileContents.NotRiivolution
        for (file in candidates) {
            val contents = files[file.id]
                ?: permits.withPermit { repository.fileContents(file.id) }
                    .getOrElse { return Result.failure(it) }
                    .also { files[file.id] = it }
            if (contents != GbFileContents.NotRiivolution) {
                answer = contents
                break
            }
        }
        mods[modId] = answer
        return Result.success(answer)
    }

    internal companion object {
        const val MAX_REQUESTS = 3
        const val FILES_CHECKED = 4
    }
}
