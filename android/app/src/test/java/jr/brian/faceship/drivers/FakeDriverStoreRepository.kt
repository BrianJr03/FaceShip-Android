package jr.brian.faceship.drivers

import java.io.File

/** A driver store held in memory; [selected] records each choice. */
class FakeDriverStoreRepository(
    var state: DriverStoreState = DriverStoreState(),
    var folderPackage: StoredDriver? = null,
) : DriverStoreRepository {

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
}
