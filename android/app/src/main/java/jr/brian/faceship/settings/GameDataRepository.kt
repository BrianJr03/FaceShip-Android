package jr.brian.faceship.settings

import androidx.compose.runtime.Immutable

/** A folder the game reads, and where the player finds it (`Android/data/...`). */
@Immutable
data class GameFolder(val present: Boolean, val path: String)

/** What `driver/` holds: nothing, an AdrenoTools package, or a `meta.json` that can't be read. */
@Immutable
sealed interface DriverPackageStatus {
    data object None : DriverPackageStatus

    data class Installed(val name: String, val driverVersion: String?, val packageVersion: String?) : DriverPackageStatus

    data object Unreadable : DriverPackageStatus
}

/** `hd/pack`: [present] once it has its manifest; [sizeBytes] is everything in the folder. */
@Immutable
data class HdPackStatus(val present: Boolean, val path: String, val sizeBytes: Long)

/** One of the game's crash reports in `sb4-recomp/crashes`. */
@Immutable
data class CrashReportFile(val name: String, val modifiedMillis: Long, val sizeBytes: Long)

/** The game's files as the Settings tab shows them; [crashReports] newest first. */
@Immutable
data class GameDataStatus(
    val gameFiles: GameFolder,
    val driver: DriverPackageStatus,
    /** Where a driver package goes. */
    val driverPath: String,
    val hdPack: HdPackStatus,
    val crashReports: List<CrashReportFile>,
)

/** What a folder holds, to tell when a copy into it has stopped: file count, total size, newest change. */
@Immutable
data class FolderContents(val files: Int, val bytes: Long, val newestMillis: Long)

/** The game files folder; [contents] only once its marker is there, since walking it is not free. */
@Immutable
data class GameFilesSnapshot(val folder: GameFolder, val contents: FolderContents? = null)

/** A file to hand to the share sheet: its content URI and type. */
data class ShareTarget(val uri: String, val mimeType: String)

/** The game's files in the app's external files folder. */
interface GameDataRepository {
    suspend fun status(): Result<GameDataStatus>

    /** `extracted/`, or [folder] (a plain name in the files folder, for a dev extra) instead. */
    suspend fun gameFiles(folder: String? = null): Result<GameFilesSnapshot>

    suspend fun deleteCrashReport(name: String): Result<Unit>

    suspend fun shareCrashReport(name: String): Result<ShareTarget>
}
