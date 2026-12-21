package jr.brian.faceship.settings

/** Game files held in memory; each call can be made to fail. */
class FakeGameDataRepository(
    var status: GameDataStatus = status(),
    var failStatus: Boolean = false,
    var failDelete: Boolean = false,
    var failShare: Boolean = false,
) : GameDataRepository {

    var statusCalls = 0
        private set
    val deleted = mutableListOf<String>()

    override suspend fun status(): Result<GameDataStatus> {
        statusCalls++
        return if (failStatus) Result.failure(IllegalStateException("unreadable")) else Result.success(status)
    }

    /** What [gameFiles] returns for each folder asked (null is `extracted/`); defaults to [status]'s. */
    var gameFiles: (String?) -> Result<GameFilesSnapshot> = { Result.success(GameFilesSnapshot(status.gameFiles, FolderContents(1, 1, 0))) }
    val gameFilesAsked = mutableListOf<String?>()

    override suspend fun gameFiles(folder: String?): Result<GameFilesSnapshot> {
        gameFilesAsked += folder
        return gameFiles.invoke(folder)
    }

    override suspend fun deleteCrashReport(name: String): Result<Unit> {
        if (failDelete) return Result.failure(IllegalStateException("not deleted"))
        deleted += name
        status = status.copy(crashReports = status.crashReports.filterNot { it.name == name })
        return Result.success(Unit)
    }

    override suspend fun shareCrashReport(name: String): Result<ShareTarget> =
        if (failShare) Result.failure(IllegalStateException("gone")) else Result.success(ShareTarget("content://test/$name", "text/plain"))

    companion object {
        const val REPORT = "crash-20261221-101500.txt"

        fun status(reports: List<String> = listOf(REPORT)) = GameDataStatus(
            gameFiles = GameFolder(present = true, path = "Android/data/x/files/extracted"),
            driver = DriverPackageStatus.None,
            driverPath = "Android/data/x/files/driver",
            hdPack = HdPackStatus(present = false, path = "Android/data/x/files/hd/pack", sizeBytes = 0),
            crashReports = reports.map { CrashReportFile(it, 0L, 1L) },
        )
    }
}
