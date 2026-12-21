package jr.brian.faceship.drivers

import java.io.File

/** A driver store held in memory; [selected] records each choice. */
class FakeDriverStoreRepository(
    var state: DriverStoreState = DriverStoreState(),
    var folderPackage: StoredDriver? = null,
    /** What useZipPackage answers for any uri: the driver it imports, or the failure. */
    var zipPackage: Result<StoredDriver> = Result.failure(IllegalStateException("no zip")),
) : DriverStoreRepository {

    val zipUris = mutableListOf<String>()

    val selected = mutableListOf<String>()

    override suspend fun state(): Result<DriverStoreState> = Result.success(state)

    override suspend fun importFolder(folder: File): Result<StoredDriver> =
        Result.failure(UnsupportedOperationException("not in the fake"))

    override suspend fun select(key: String): Result<Unit> {
        val active = if (key == SYSTEM_DRIVER) {
            ActiveDriver.System
        } else {
            state.drivers.firstOrNull { it.id == key }?.let { ActiveDriver.Custom(it) }
                ?: return Result.failure(IllegalArgumentException("no such driver: $key"))
        }
        selected += key
        state = state.copy(active = active, crash = null)
        return Result.success(Unit)
    }

    override suspend fun remove(id: String): Result<Unit> {
        state = state.copy(drivers = state.drivers.filterNot { it.id == id })
        return Result.success(Unit)
    }

    override suspend fun useFolderPackage(): Result<StoredDriver> {
        val driver = folderPackage ?: return Result.failure(IllegalStateException("no package"))
        state = state.copy(drivers = state.drivers + driver)
        return select(driver.id).map { driver }
    }

    override suspend fun useZipPackage(uri: String): Result<StoredDriver> {
        zipUris += uri
        val driver = zipPackage.getOrElse { return Result.failure(it) }
        if (state.drivers.none { it.id == driver.id }) state = state.copy(drivers = state.drivers + driver)
        return select(driver.id).map { driver }
    }
}
