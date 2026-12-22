package jr.brian.faceship.settings

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import dagger.hilt.android.qualifiers.ApplicationContext
import javax.inject.Inject
import javax.inject.Singleton
import jr.brian.faceship.touch.TouchControlsMode
import jr.brian.faceship.touch.TouchOpacity
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.withContext

/** Settings in the main process's preferences; a write reaches every collector (both screens) at once. */
@Singleton
class PrefsSettingsRepository internal constructor(
    private val prefs: Lazy<SharedPreferences>,
    private val io: CoroutineDispatcher,
) : SettingsRepository {

    @Inject
    constructor(@ApplicationContext context: Context) : this(
        prefs = lazy { context.getSharedPreferences(PREFS, Context.MODE_PRIVATE) },
        io = Dispatchers.IO,
    )

    override val settings: Flow<AppSettings> = callbackFlow {
        val store = prefs.value
        val listener = SharedPreferences.OnSharedPreferenceChangeListener { changed, _ -> trySend(changed.read()) }
        store.registerOnSharedPreferenceChangeListener(listener)
        send(store.read())
        awaitClose { store.unregisterOnSharedPreferenceChangeListener(listener) }
    }.distinctUntilChanged().flowOn(io)

    override suspend fun setAnimateStars(on: Boolean): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_ANIMATE_STARS, on) }
            check(store.read().animateStars == on) { "settings not saved" }
        }
    }

    override suspend fun setShipPosition(position: ShipPosition?): Result<Unit> = withContext(io) {
        runCatching {
            val saved = position?.let { ShipPosition.clamped(it.x, it.y) ?: error("not a position") }
            val store = prefs.value
            store.edit(commit = true) {
                if (saved == null) {
                    remove(KEY_SHIP_X)
                    remove(KEY_SHIP_Y)
                } else {
                    putFloat(KEY_SHIP_X, saved.x)
                    putFloat(KEY_SHIP_Y, saved.y)
                }
            }
            check(store.read().shipPosition == saved) { "settings not saved" }
        }
    }

    override suspend fun setShipSize(size: ShipSize): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putString(KEY_SHIP_SIZE, size.key) }
            check(store.read().shipSize == size) { "settings not saved" }
        }
    }

    override suspend fun setActiveDriver(key: String): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putString(KEY_ACTIVE_DRIVER, key) }
            check(store.read().driver.chosen == key) { "settings not saved" }
        }
    }

    override suspend fun setUseSecondScreen(on: Boolean): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_USE_SECOND_SCREEN, on) }
            check(store.read().useSecondScreen == on) { "settings not saved" }
        }
    }

    override suspend fun setTheme(choice: ThemeChoice): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putString(KEY_THEME, choice.key) }
            check(store.read().theme == choice) { "settings not saved" }
        }
    }

    override suspend fun setDiscoverRiivolutionOnly(on: Boolean): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_DISCOVER_RIIVOLUTION_ONLY, on) }
            check(store.read().discoverRiivolutionOnly == on) { "settings not saved" }
        }
    }

    override suspend fun setUseGameArt(on: Boolean): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_USE_GAME_ART, on) }
            check(store.read().useGameArt == on) { "settings not saved" }
        }
    }

    override suspend fun setStarPointer(on: Boolean): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_STAR_POINTER, on) }
            check(store.read().starPointer == on) { "settings not saved" }
        }
    }

    override suspend fun setGalaxyBannerDismissed(): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_GALAXY_BANNER_DISMISSED, true) }
            check(store.read().galaxyBannerDismissed) { "settings not saved" }
        }
    }

    override suspend fun setAvoidCutout(on: Boolean): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_AVOID_CUTOUT, on) }
            check(store.read().avoidCutout == on) { "settings not saved" }
        }
    }

    override suspend fun setShowPauseButton(show: Boolean): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putBoolean(KEY_SHOW_PAUSE_BUTTON, show) }
            check(store.read().showPauseButton == show) { "settings not saved" }
        }
    }

    override suspend fun setTouchControls(mode: TouchControlsMode): Result<Unit> = withContext(io) {
        runCatching {
            val store = prefs.value
            store.edit(commit = true) { putString(KEY_TOUCH_CONTROLS, mode.key) }
            check(store.read().touchControls == mode) { "settings not saved" }
        }
    }

    override suspend fun setTouchOpacity(opacity: Float): Result<Unit> = withContext(io) {
        runCatching {
            val saved = TouchOpacity.clamp(opacity)
            val store = prefs.value
            store.edit(commit = true) { putFloat(KEY_TOUCH_OPACITY, saved) }
            check(store.read().touchOpacity == saved) { "settings not saved" }
        }
    }

    private fun SharedPreferences.read(): AppSettings {
        val defaults = AppSettings()
        return AppSettings(
            animateStars = getBoolean(KEY_ANIMATE_STARS, defaults.animateStars),
            shipPosition = readShipPosition(),
            shipSize = ShipSize.fromKey(getString(KEY_SHIP_SIZE, null)),
            driver = DriverSetting(chosen = getString(KEY_ACTIVE_DRIVER, null), legacyChoice = getString(KEY_DRIVER, null)),
            useSecondScreen = getBoolean(KEY_USE_SECOND_SCREEN, defaults.useSecondScreen),
            theme = ThemeChoice.fromKey(getString(KEY_THEME, null)),
            discoverRiivolutionOnly = getBoolean(KEY_DISCOVER_RIIVOLUTION_ONLY, defaults.discoverRiivolutionOnly),
            useGameArt = getBoolean(KEY_USE_GAME_ART, defaults.useGameArt),
            starPointer = getBoolean(KEY_STAR_POINTER, defaults.starPointer),
            galaxyBannerDismissed = getBoolean(KEY_GALAXY_BANNER_DISMISSED, defaults.galaxyBannerDismissed),
            avoidCutout = getBoolean(KEY_AVOID_CUTOUT, defaults.avoidCutout),
            showPauseButton = getBoolean(KEY_SHOW_PAUSE_BUTTON, defaults.showPauseButton),
            touchControls = TouchControlsMode.fromKey(getString(KEY_TOUCH_CONTROLS, null)),
            touchOpacity = TouchOpacity.clamp(getFloat(KEY_TOUCH_OPACITY, defaults.touchOpacity)),
        )
    }

    private fun SharedPreferences.readShipPosition(): ShipPosition? {
        if (!contains(KEY_SHIP_X) || !contains(KEY_SHIP_Y)) return null
        return ShipPosition.clamped(getFloat(KEY_SHIP_X, Float.NaN), getFloat(KEY_SHIP_Y, Float.NaN))
    }

    internal companion object {
        /**
         * Also read by the `:game` process through [GameDriverSetting], [ScreenSetting] (second
         * screen, camera cutout, pause button), [ThemeSetting] (theme, game art and Star Pointer) and
         * TouchControlsSetting (touch controls and their opacity).
         */
        const val PREFS = "settings"
        /** Before the driver store: `system` or `package`. Read only, by the migration. */
        const val KEY_DRIVER = "driver"
        const val KEY_ACTIVE_DRIVER = "active_driver"
        const val KEY_USE_SECOND_SCREEN = "use_second_screen"
        const val KEY_ANIMATE_STARS = "animate_stars"
        const val KEY_THEME = "theme"
        const val KEY_USE_GAME_ART = "use_game_art"
        const val KEY_STAR_POINTER = "star_pointer"
        const val KEY_GALAXY_BANNER_DISMISSED = "galaxy_banner_dismissed"
        const val KEY_SHIP_X = "ship_x"
        const val KEY_SHIP_Y = "ship_y"
        const val KEY_SHIP_SIZE = "ship_size"
        const val KEY_DISCOVER_RIIVOLUTION_ONLY = "discover_riivolution_only"
        const val KEY_AVOID_CUTOUT = "avoid_cutout"
        const val KEY_SHOW_PAUSE_BUTTON = "show_pause_button"
        const val KEY_TOUCH_CONTROLS = "touch_controls"
        const val KEY_TOUCH_OPACITY = "touch_opacity"
    }
}
