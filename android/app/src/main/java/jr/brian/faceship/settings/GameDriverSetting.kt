package jr.brian.faceship.settings

import android.content.Context
import jr.brian.faceship.drivers.DriverMigration
import jr.brian.faceship.drivers.DriverStoreDirs

/**
 * The saved driver choice for GameActivity in the `:game` process. Each Play starts that process
 * anew, so it reads what the home screen last committed. Read only: this process never writes
 * the main process's preferences.
 */
object GameDriverSetting {

    /** `system` or a store id, which may no longer be in the store. */
    @JvmStatic
    fun activeKey(context: Context): String {
        val prefs = context.getSharedPreferences(PrefsSettingsRepository.PREFS, Context.MODE_PRIVATE)
        return DriverMigration.activeKey(
            chosen = prefs.getString(PrefsSettingsRepository.KEY_ACTIVE_DRIVER, null),
            legacyChoice = prefs.getString(PrefsSettingsRepository.KEY_DRIVER, null),
            migratedId = DriverMigration.migratedId(DriverStoreDirs.of(context)),
        )
    }
}
