package jr.brian.faceship.mods

import kotlinx.coroutines.flow.Flow

/**
 * GameBanana's Super Mario Galaxy 2 mods, through the desktop launcher's own code on the Rust
 * side: mods rated for adults are left out, and files are downloaded from GameBanana's hosts
 * only, MD5 checked. Every call runs off the main thread and reports failure as a [Result] (a
 * [ModBridgeException] carries the Rust side's English message).
 */
interface GameBananaRepository {

    /**
     * A page (1-based) of what GameBanana finds for [query]; when blank, every mod in [sort] order.
     * With [categoryId], only that category's mods.
     */
    suspend fun search(
        query: String = "",
        page: Int = 1,
        sort: GbSort = GbSort.MostDownloaded,
        categoryId: Long? = null,
    ): Result<GbPage>

    /** The game's mod categories that have mods. */
    suspend fun categories(): Result<List<GbCategory>>

    suspend fun details(modId: Long): Result<GbModDetails>

    /** Whether file [fileId] is a Riivolution mod, by the list of what its archive holds. */
    suspend fun fileContents(fileId: Long): Result<GbFileContents>

    /**
     * Downloads [file] of mod [modId] and installs it as mods named after [displayName]. Only
     * [GbFile.installable] files (zip, 7z and rar archives). [update] replaces the mod already
     * installed (see [ModRepository.installArchive]). Cancelling the collection stops the download.
     */
    fun install(modId: Long, file: GbFile, displayName: String, update: String? = null): Flow<GbInstallState>
}
