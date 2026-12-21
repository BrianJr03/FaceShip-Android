package jr.brian.faceship.settings

import android.content.Context
import androidx.core.content.FileProvider
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import jr.brian.faceship.safemode.isCrashReport
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * The game's files in the app's external files folder, laid out as GameActivity and the game use
 * them: `extracted/`, `driver/meta.json`, `hd/pack` and `sb4-recomp/crashes`.
 */
class DeviceGameDataRepository internal constructor(
    private val home: () -> File,
    private val io: CoroutineDispatcher,
    private val contentUri: (File) -> String,
) : GameDataRepository {

    @Inject
    constructor(@ApplicationContext context: Context) : this(
        home = { context.getExternalFilesDir(null) ?: context.filesDir },
        io = Dispatchers.IO,
        contentUri = { FileProvider.getUriForFile(context, context.packageName + AUTHORITY_SUFFIX, it).toString() },
    )

    private val crashDir: File
        get() = File(File(home(), SETTINGS_DIR), CRASHES_DIR)

    override suspend fun status(): Result<GameDataStatus> = withContext(io) {
        runCatching {
            val root = home()
            val extracted = File(root, GAME_FILES)
            val pack = File(File(root, HD_DIR), HD_PACK)
            GameDataStatus(
                gameFiles = GameFolder(present = File(extracted, GAME_MARKER).isFile, path = shownPath(extracted)),
                driver = driverStatus(File(root, DRIVER_DIR)),
                driverPath = shownPath(File(root, DRIVER_DIR)),
                hdPack = HdPackStatus(
                    present = File(pack, HD_MANIFEST).isFile,
                    path = shownPath(pack),
                    sizeBytes = pack.walkTopDown().filter { it.isFile }.sumOf { it.length() },
                ),
                crashReports = crashDir.listFiles().orEmpty()
                    .filter { it.isFile && isCrashReport(it.name) }
                    .map { CrashReportFile(it.name, it.lastModified(), it.length()) }
                    .sortedWith(compareByDescending<CrashReportFile> { it.modifiedMillis }.thenByDescending { it.name }),
            )
        }
    }

    override suspend fun gameFiles(folder: String?): Result<GameFilesSnapshot> = withContext(io) {
        runCatching {
            require(folder == null || PLAIN_NAME.matches(folder)) { "not a folder name: $folder" }
            val dir = File(home(), folder ?: GAME_FILES)
            val present = File(dir, GAME_MARKER).isFile
            GameFilesSnapshot(
                folder = GameFolder(present = present, path = shownPath(dir)),
                contents = if (present) contents(dir) else null,
            )
        }
    }

    override suspend fun deleteCrashReport(name: String): Result<Unit> = withContext(io) {
        runCatching {
            val file = crashReport(name)
            check(file.delete() || !file.exists()) { "not deleted: $name" }
        }
    }

    override suspend fun shareCrashReport(name: String): Result<ShareTarget> = withContext(io) {
        runCatching {
            val file = crashReport(name)
            check(file.isFile) { "no such report: $name" }
            ShareTarget(uri = contentUri(file), mimeType = REPORT_TYPE)
        }
    }

    /** Only the game's report names, so a name can never reach outside the crash folder. */
    private fun crashReport(name: String): File {
        require(isCrashReport(name)) { "not a crash report: $name" }
        return File(crashDir, name)
    }

    private fun contents(dir: File): FolderContents {
        var files = 0
        var bytes = 0L
        var newest = 0L
        dir.walkTopDown().forEach { file ->
            newest = maxOf(newest, file.lastModified())
            if (file.isFile) {
                files++
                bytes += file.length()
            }
        }
        return FolderContents(files = files, bytes = bytes, newestMillis = newest)
    }

    private fun driverStatus(dir: File): DriverPackageStatus {
        val meta = File(dir, DRIVER_META)
        if (!meta.isFile) return DriverPackageStatus.None
        return runCatching {
            val json = JSONObject(meta.readText())
            val library = json.getString(META_LIBRARY)
            check(File(dir, library).isFile) { "driver library missing" }
            DriverPackageStatus.Installed(
                name = json.optString(META_NAME).ifBlank { library },
                driverVersion = json.optString(META_DRIVER_VERSION).ifBlank { null },
                packageVersion = json.optString(META_PACKAGE_VERSION).ifBlank { null },
            )
        }.getOrDefault(DriverPackageStatus.Unreadable)
    }

    private companion object {
        const val AUTHORITY_SUFFIX = ".files"
        const val GAME_FILES = "extracted"
        /** Every extracted disc has it; GameActivity passes `extracted/` as `--disc`. */
        const val GAME_MARKER = "sys/main.dol"
        val PLAIN_NAME = Regex("[A-Za-z0-9_-]+")
        const val DRIVER_DIR = "driver"
        const val DRIVER_META = "meta.json"
        const val META_LIBRARY = "libraryName"
        const val META_NAME = "name"
        const val META_DRIVER_VERSION = "driverVersion"
        const val META_PACKAGE_VERSION = "packageVersion"
        const val HD_DIR = "hd"
        const val HD_PACK = "pack"
        /** crates/hd `MANIFEST`: a finished pack has it. */
        const val HD_MANIFEST = "pack.toml"
        const val SETTINGS_DIR = "sb4-recomp"
        const val CRASHES_DIR = "crashes"
        const val REPORT_TYPE = "text/plain"
        const val SHOWN_FROM = "Android/data/"

        /** The path from `Android/data/` on, as a file manager shows it. */
        fun shownPath(file: File): String {
            val path = file.absolutePath
            val at = path.indexOf(SHOWN_FROM)
            return if (at >= 0) path.substring(at) else path
        }
    }
}
