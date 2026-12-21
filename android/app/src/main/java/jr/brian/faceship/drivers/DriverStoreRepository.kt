package jr.brian.faceship.drivers

import androidx.compose.runtime.Immutable
import java.io.File

/** The driver key in force, against what the store holds. */
@Immutable
sealed interface ActiveDriver {
    data object System : ActiveDriver

    data class Custom(val driver: StoredDriver) : ActiveDriver

    /** The chosen driver isn't in the store (taken out, or settings restored on another device): the system's is used. */
    data class Missing(val id: String) : ActiveDriver
}

@Immutable
data class DriverStoreState(
    val drivers: List<StoredDriver> = emptyList(),
    val active: ActiveDriver = ActiveDriver.System,
    /** The last start with a store driver crashed; kept until one starts well or the player chooses again. */
    val crash: DriverStartupCrash? = null,
    /** The last start with a store driver isn't settled yet; a look a moment later may find it crashed. */
    val startPending: Boolean = false,
    /** The device's own driver, when it could be asked. */
    val systemGpu: SystemGpu? = null,
) {
    /** The driver the next Play loads (unless the player picks the system's for one run); null for the system's. */
    val inUse: StoredDriver?
        get() = (active as? ActiveDriver.Custom)?.driver

    /** The chosen driver, when its last start crashed: Play asks before using it. */
    val crashedWith: StoredDriver?
        get() = inUse?.takeIf { it.id == crash?.driverId }
}

/** The Vulkan drivers kept in app-private storage, and which one the game loads. */
interface DriverStoreRepository {
    /**
     * Runs the one-time migration of the external `driver/` package first, and settles the last
     * start with a store driver against the system's exit records.
     */
    suspend fun state(): Result<DriverStoreState>

    /** Copies the AdrenoTools package in [folder] into the store; one already there is returned instead. */
    suspend fun importFolder(folder: File): Result<StoredDriver>

    /** Makes [key] (`system` or a store id) the driver the game loads, and clears the crash record. */
    suspend fun select(key: String): Result<Unit>

    /** Takes [id] out of the store; the system's driver is chosen if it was the active one. */
    suspend fun remove(id: String): Result<Unit>

    /** Imports the package in the external `driver/` folder (if new) and selects it. */
    suspend fun useFolderPackage(): Result<StoredDriver>

    /**
     * Imports the AdrenoTools zip at [uri] (a picked document; if new) and selects it. A zip
     * that can't be used fails with a [DriverPackageException] saying why.
     */
    suspend fun useZipPackage(uri: String): Result<StoredDriver>
}
