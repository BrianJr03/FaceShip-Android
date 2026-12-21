package jr.brian.faceship.drivers

import android.content.Context
import java.io.File
import java.io.IOException

/**
 * Once per install, the AdrenoTools package players kept in the external `driver/` folder joins
 * the store, and stays in use when "use the package" was the choice. Writes no preferences (the
 * `:game` process may run it), so [activeKey] reads the migrated id from [migratedId] instead.
 * The external folder is left as it is: it is the player's own copy in shared storage.
 */
object DriverMigration {
    private const val MIGRATED = "migrated-v1"
    private const val LEGACY_DIR = "driver"

    /** What the old Settings stored for "the system's driver"; anything else meant the package. */
    const val LEGACY_SYSTEM = "system"

    @JvmStatic
    fun migrate(context: Context, nowMillis: Long) {
        val external = context.getExternalFilesDir(null)
        migrate(
            dirs = DriverStoreDirs.of(context),
            legacy = external?.let { File(it, LEGACY_DIR) },
            oldCopy = File(context.filesDir, LEGACY_DIR),
            nowMillis = nowMillis,
        )
    }

    /**
     * Imports [legacy]'s package, if it has a usable one, and records its id; deletes [oldCopy]
     * (the copy the old launch made, app-private). Does nothing once recorded. A package that
     * can't be read counts as none; an I/O failure while copying leaves it to the next call.
     */
    @Throws(IOException::class)
    fun migrate(dirs: DriverStoreDirs, legacy: File?, oldCopy: File?, nowMillis: Long) {
        if (marker(dirs).exists()) return
        val id = legacy?.takeIf { File(it, DriverPackage.META).isFile }?.let { dir ->
            try {
                DriverStore.import(dirs, dir, nowMillis).id
            } catch (e: DriverPackageException) {
                null
            }
        }
        oldCopy?.deleteRecursively()
        DriverStore.withLock(dirs) { LaunchRecords.write(marker(dirs), id.orEmpty()) }
    }

    /** The driver the migration brought in; null when there was none or it hasn't run. */
    @JvmStatic
    fun migratedId(dirs: DriverStoreDirs): String? =
        LaunchRecords.read(marker(dirs))?.trim()?.takeIf { DriverStore.isId(it) }

    /**
     * The driver key in force: the one chosen in Settings, else what the old setting meant (the
     * system's, or the package, now the migrated driver), else the system's.
     */
    fun activeKey(chosen: String?, legacyChoice: String?, migratedId: String?): String = when {
        chosen != null && (chosen == SYSTEM_DRIVER || DriverStore.isId(chosen)) -> chosen
        legacyChoice == LEGACY_SYSTEM -> SYSTEM_DRIVER
        else -> migratedId ?: SYSTEM_DRIVER
    }

    private fun marker(dirs: DriverStoreDirs) = File(dirs.state, MIGRATED)
}
