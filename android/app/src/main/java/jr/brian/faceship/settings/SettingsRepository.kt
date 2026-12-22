package jr.brian.faceship.settings

import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import jr.brian.faceship.R
import jr.brian.faceship.touch.TouchControlsMode
import jr.brian.faceship.touch.TouchOpacity
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/**
 * Where the player dragged the ship on the top screen, as shares (0 to 1) of the room it can move
 * in: 0 is the start or top edge, 1 the end or bottom edge, so it holds across sizes and rotation.
 */
@Immutable
data class ShipPosition(val x: Float, val y: Float) {
    companion object {
        /** [x] and [y] kept on screen; null when either is not a number. */
        fun clamped(x: Float, y: Float): ShipPosition? =
            if (x.isNaN() || y.isNaN()) null else ShipPosition(x.coerceIn(0f, 1f), y.coerceIn(0f, 1f))
    }
}

/**
 * The saved Vulkan driver choice: [chosen] is `system` or a driver store id, null until one is
 * chosen; [legacyChoice] is what Settings stored before the store (`system` or `package`).
 * DriverMigration.activeKey turns them into the key in force.
 */
@Immutable
data class DriverSetting(val chosen: String? = null, val legacyChoice: String? = null)

/** How big the ship (or planet) draws on the top screen; [key] is what the preferences store. */
enum class ShipSize(val key: String, @param:StringRes val labelRes: Int) {
    Small("small", R.string.settings_ship_size_small),
    Medium("medium", R.string.settings_ship_size_medium),
    Large("large", R.string.settings_ship_size_large),
    ;

    companion object {
        fun fromKey(key: String?): ShipSize = entries.firstOrNull { it.key == key } ?: Large
    }
}

/** The player's app settings. Defaults apply until a value is saved. */
@Immutable
data class AppSettings(
    val animateStars: Boolean = true,
    /** Null: the ship's own corner. */
    val shipPosition: ShipPosition? = null,
    val shipSize: ShipSize = ShipSize.Large,
    val driver: DriverSetting = DriverSetting(),
    /** False keeps the bottom screen off on a dual-screen device: one-screen layouts at home and in game. */
    val useSecondScreen: Boolean = true,
    val theme: ThemeChoice = ThemeChoice.Observatory,
    /** Discover hides GameBanana mods whose files show no Riivolution mod. */
    val discoverRiivolutionOnly: Boolean = false,
    /** The Galaxy theme draws the pictures taken from the game files; false keeps it to colors. */
    val useGameArt: Boolean = true,
    /** The Galaxy theme's Star Pointer marks the gamepad focus; false leaves the ring alone. */
    val starPointer: Boolean = true,
    /** The home screen's "Try the Galaxy theme" banner was acted on or dismissed, so it stays away. */
    val galaxyBannerDismissed: Boolean = false,
    /** The screens and the game keep clear of a camera cutout; only offered where a display has one. */
    val avoidCutout: Boolean = true,
    /** One screen: the pause button over the game. Back opens pause either way. */
    val showPauseButton: Boolean = true,
    /** On-screen controls over the game; the game reads both as it starts. */
    val touchControls: TouchControlsMode = TouchControlsMode.Auto,
    val touchOpacity: Float = TouchOpacity.DEFAULT,
)

interface SettingsRepository {
    /** The current settings, then every change. */
    val settings: Flow<AppSettings>

    suspend fun setAnimateStars(on: Boolean): Result<Unit>

    /** Saves [position] (clamped on screen), or forgets it with null. */
    suspend fun setShipPosition(position: ShipPosition?): Result<Unit>

    suspend fun setShipSize(size: ShipSize): Result<Unit>

    /** Saves `system` or a driver store id as the driver the game loads. */
    suspend fun setActiveDriver(key: String): Result<Unit>

    suspend fun setUseSecondScreen(on: Boolean): Result<Unit>

    suspend fun setTheme(choice: ThemeChoice): Result<Unit>

    suspend fun setDiscoverRiivolutionOnly(on: Boolean): Result<Unit>

    /**
     * The saved "Use game art" choice, then each change: whether the Galaxy theme draws its
     * pictures (LocalFsThemeArt reads this) or keeps to its colors.
     */
    val useGameArt: Flow<Boolean>
        get() = settings.map { it.useGameArt }.distinctUntilChanged()

    suspend fun setUseGameArt(on: Boolean): Result<Unit>

    suspend fun setStarPointer(on: Boolean): Result<Unit>

    suspend fun setGalaxyBannerDismissed(): Result<Unit>

    suspend fun setAvoidCutout(on: Boolean): Result<Unit>

    suspend fun setShowPauseButton(show: Boolean): Result<Unit>

    suspend fun setTouchControls(mode: TouchControlsMode): Result<Unit>

    /** Saves [opacity] kept in range and on a step ([TouchOpacity.clamp]). */
    suspend fun setTouchOpacity(opacity: Float): Result<Unit>
}
