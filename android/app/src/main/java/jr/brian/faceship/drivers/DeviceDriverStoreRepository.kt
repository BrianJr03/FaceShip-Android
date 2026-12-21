package jr.brian.faceship.drivers

import android.content.Context
import android.util.Log
import androidx.core.net.toUri
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton
import jr.brian.faceship.settings.SettingsRepository
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** The store in `noBackupFilesDir`; the choice is saved through [settings] (settings.xml). */
@Singleton
class DeviceDriverStoreRepository internal constructor(
    private val dirs: DriverStoreDirs,
    private val legacyDir: () -> File?,
    private val oldCopy: File?,
    private val zipStaging: File,
    private val openDocument: (String) -> InputStream,
    private val settings: SettingsRepository,
    private val exits: GameExitSource,
    private val gpu: GpuProbe,
    private val io: CoroutineDispatcher,
    private val clock: () -> Long,
    private val log: (String, Throwable) -> Unit = { _, _ -> },
) : DriverStoreRepository {

    private val zipImport = Mutex()

    @Inject
    constructor(
        @ApplicationContext context: Context,
        settings: SettingsRepository,
        exits: GameExitSource,
        gpu: GpuProbe,
    ) : this(
        dirs = DriverStoreDirs.of(context),
        legacyDir = { context.getExternalFilesDir(null)?.let { File(it, LEGACY_DIR) } },
        oldCopy = File(context.filesDir, LEGACY_DIR),
        zipStaging = File(context.noBackupFilesDir, ZIP_STAGING_DIR),
        openDocument = { uri -> context.contentResolver.openInputStream(uri.toUri()) ?: throw FileNotFoundException(uri) },
        settings = settings,
        exits = exits,
        gpu = gpu,
        io = Dispatchers.IO,
        clock = System::currentTimeMillis,
        log = { message, error -> Log.w(TAG, message, error) },
    )

    override suspend fun state(): Result<DriverStoreState> = withContext(io) {
        runCatching {
            migrate()
            resolveLastStart()
            val drivers = DriverStore.list(dirs)
            val key = activeKey()
            val active = when (key) {
                SYSTEM_DRIVER -> ActiveDriver.System
                else -> drivers.firstOrNull { it.id == key }?.let { ActiveDriver.Custom(it) } ?: ActiveDriver.Missing(key)
            }
            DriverStoreState(
                drivers = drivers,
                active = active,
                crash = DriverLaunch.crash(dirs),
                startPending = DriverLaunch.startPending(dirs),
                systemGpu = gpu.systemGpu(),
            )
        }
    }

    override suspend fun importFolder(folder: File): Result<StoredDriver> = withContext(io) {
        runCatching { DriverStore.import(dirs, folder, clock()) }
    }

    override suspend fun select(key: String): Result<Unit> = withContext(io) {
        runCatching {
            require(key == SYSTEM_DRIVER || DriverStore.find(dirs, key) != null) { "no such driver: $key" }
            DriverLaunch.clearRecords(dirs)
            settings.setActiveDriver(key).getOrThrow()
        }
    }

    override suspend fun remove(id: String): Result<Unit> = withContext(io) {
        runCatching {
            if (activeKey() == id) settings.setActiveDriver(SYSTEM_DRIVER).getOrThrow()
            if (DriverLaunch.crash(dirs)?.driverId == id) DriverLaunch.clearRecords(dirs)
            DriverStore.remove(dirs, id)
            Unit
        }
    }

    override suspend fun useFolderPackage(): Result<StoredDriver> = withContext(io) {
        runCatching {
            val folder = legacyDir() ?: throw IOException("no external files folder")
            val driver = DriverStore.import(dirs, folder, clock())
            select(driver.id).getOrThrow()
            driver
        }
    }

    override suspend fun useZipPackage(uri: String): Result<StoredDriver> = withContext(io) {
        zipImport.withLock {
            runCatching {
                // Whatever is here was left by an import the process died in.
                zipStaging.deleteRecursively()
                try {
                    val unpacked = File(zipStaging, UUID.randomUUID().toString())
                    DriverZip.unpack({ openDocument(uri) }, unpacked)
                    val driver = DriverStore.import(dirs, unpacked, clock())
                    select(driver.id).getOrThrow()
                    driver
                } finally {
                    zipStaging.deleteRecursively()
                }
            }.onFailure { log("driver zip not imported", it) }
        }
    }

    private suspend fun activeKey(): String {
        val saved = settings.settings.first().driver
        return DriverMigration.activeKey(saved.chosen, saved.legacyChoice, DriverMigration.migratedId(dirs))
    }

    private fun resolveLastStart() {
        try {
            DriverLaunch.resolve(dirs, exits.exits(), exits.gameProcess)
        } catch (e: IOException) {
            // The trial stays; the next look settles it.
        }
    }

    private fun migrate() {
        try {
            DriverMigration.migrate(dirs, legacyDir(), oldCopy, clock())
        } catch (e: IOException) {
            // Doesn't hide the store; tried again on the next look.
        }
    }

    private companion object {
        const val LEGACY_DIR = "driver"
        const val ZIP_STAGING_DIR = "driver-zip"
        const val TAG = "DriverStore"
    }
}
