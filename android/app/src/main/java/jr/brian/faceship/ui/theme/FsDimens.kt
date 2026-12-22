package jr.brian.faceship.ui.theme

import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** 4/8-based spacing. Related items sit [sm] apart or less; groups get [xl] or more. */
@Immutable
data class FsSpacing(
    val xs: Dp = 4.dp,
    val sm: Dp = 8.dp,
    val md: Dp = 12.dp,
    val lg: Dp = 16.dp,
    val xl: Dp = 24.dp,
    val xxl: Dp = 32.dp,
    val xxxl: Dp = 48.dp,
)

@Immutable
data class FsShapes(
    val small: CornerBasedShape = RoundedCornerShape(8.dp),
    val medium: CornerBasedShape = RoundedCornerShape(14.dp),
    val large: CornerBasedShape = RoundedCornerShape(20.dp),
    val pill: CornerBasedShape = RoundedCornerShape(percent = 50),
)

/** Soft depth: resting cards sit flat on a border; focus lifts. */
@Immutable
data class FsElevation(
    val flat: Dp = 0.dp,
    val raised: Dp = 2.dp,
    val focused: Dp = 10.dp,
    /** Alpha of [FsColors.shadow] for spot and ambient shadows. */
    val shadowAlpha: Float = 0.35f,
)

/**
 * Gamepad focus: a gold ring drawn [ringGap] outside the control (so it stays visible on a gold
 * fill), a warm glow and a slight scale. Sized for couch distance on both Thor screens.
 */
@Immutable
data class FsFocus(
    val ringWidth: Dp = 3.dp,
    val ringGap: Dp = 3.dp,
    val borderWidth: Dp = 1.dp,
    /** Focal controls such as Play. */
    val scaleControl: Float = 1.06f,
    /** Rows and cards, where a big scale would crowd neighbors. */
    val scaleRow: Float = 1.02f,
    /** Picture tiles side by side, such as the app icon choices. */
    val scaleTile: Float = 1.04f,
    /** The accent outline of a chosen tile. */
    val selectedWidth: Dp = 2.dp,
    val minTarget: Dp = 48.dp,
    /** Minimum height of a compact bottom-screen touch button (the deck's Import and Play). */
    val touchActionHeight: Dp = 64.dp,
    /** A slider row's track and thumb (FsSliderRow). */
    val sliderTrack: Dp = 6.dp,
    val sliderThumb: Dp = 20.dp,
    /** Warm [FsColors.focusGlow] behind the focused control: blur radius, spread and peak alpha. */
    val glowRadius: Dp = 18.dp,
    val glowSpread: Dp = 2.dp,
    val glowAlpha: Float = 0.42f,
    /** Galaxy's Star Pointer on the ring's top end corner ([FsSky.focusPip]): its side. */
    val pipSize: Dp = 14.dp,
    /** How far the pip turns (degrees) as it settles onto a newly focused control. */
    val pipTurn: Float = 15f,
)

/** The Observatory sky: starfield density and look, and the planet and ship marks' sizes. */
@Immutable
data class FsSky(
    val starCount: Int = 140,
    /** Bright four-point sparkles among the stars. */
    val sparkleCount: Int = 6,
    /** Sparkles take these colors in turn; empty draws them in [FsColors.star] like the stars. */
    val sparkleColors: List<Color> = emptyList(),
    val starRadiusMin: Dp = 0.6.dp,
    val starRadiusMax: Dp = 1.4.dp,
    val sparkleRadius: Dp = 4.dp,
    val starAlphaMin: Float = 0.25f,
    val starAlphaMax: Float = 0.85f,
    /** How far a twinkling star dims at the bottom of its cycle (0 = never, 1 = fully). */
    val twinkleDepth: Float = 0.6f,
    /** Share of the stars that twinkle. */
    val twinkleShare: Float = 0.4f,
    /** Nebula glow radius as a share of the screen's longer side. */
    val nebulaReach: Float = 0.7f,
    /** False leaves the ground flat (OLED: true black, no lit pixels behind the stars). */
    val nebulaGlow: Boolean = true,
    val planetLarge: Dp = 208.dp,
    val planetSmall: Dp = 72.dp,
    /** A mod's cover beside its name in a Loadout row: square, under the row's 48 dp height. */
    val rowArt: Dp = 40.dp,
    /** A theme's preview in the picker: the ground, a panel and the accent. */
    val swatchWidth: Dp = 56.dp,
    val swatchHeight: Dp = 40.dp,
    val swatchDot: Dp = 12.dp,
    /** A theme that can't be chosen yet shows its swatch at this opacity. */
    val swatchDisabledAlpha: Float = 0.4f,
    /** An app icon choice in Settings: the tile's width and its icon preview, with the chosen check. */
    val appIconTile: Dp = 128.dp,
    val appIconPreview: Dp = 72.dp,
    val appIconBadge: Dp = 22.dp,
    /** Home's ship: as tall as [planetLarge]'s sphere, so it keeps the planet's clearances. */
    val ship: Dp = 120.dp,
    /** The ship's gold halo: radius as a share of [ship], and strength at its center. */
    val shipGlowReach: Float = 0.62f,
    val shipGlowAlpha: Float = 0.32f,
    /** How far the ship bobs up and down while the stars move. */
    val shipBob: Dp = 3.dp,
    /** The Small and Medium ship size settings as shares of the full marks ([ship], [planetLarge]). */
    val shipScaleSmall: Float = 0.5f,
    val shipScaleMedium: Float = 0.75f,
    /**
     * The game's skybox behind the top screen's showcase (Galaxy, with game art) sits under the
     * void at this opacity, so text keeps its contrast even over the skybox's brightest pixels.
     */
    val backdropScrimAlpha: Float = 0.82f,
    /** A burst of Star Bits when a mod is installed and ready to play (Galaxy). */
    val starBitBurst: Boolean = false,
    val starBitCount: Int = 14,
    val starBitRadius: Dp = 6.dp,
    /** How far the Star Bits fly from the center. */
    val starBitReach: Dp = 140.dp,
    /** A Star Pointer marks the gamepad focus beside the ring (Galaxy). */
    val focusPip: Boolean = false,
)

/**
 * The on-screen touch controls over the game: a floating stick at the bottom start and the
 * buttons at the bottom end. Phone sizes, with a bigger stick where the shorter side reaches
 * [largeScreenMin] (an unfolded foldable, a tablet). Opacities are over the game's picture.
 */
@Immutable
data class FsTouchControls(
    val stickBase: Dp = 128.dp,
    val stickKnob: Dp = 56.dp,
    val stickBaseLarge: Dp = 144.dp,
    val stickKnobLarge: Dp = 64.dp,
    val largeScreenMin: Dp = 600.dp,
    /** A, the focal button. */
    val primaryButton: Dp = 76.dp,
    val button: Dp = 64.dp,
    /** Z and C, the Nunchuk's shoulder buttons. */
    val pillWidth: Dp = 80.dp,
    val pillHeight: Dp = 56.dp,
    /** Between controls in a cluster ([FsSpacing.md]). */
    val gap: Dp = 12.dp,
    /** From the safe edges to the clusters ([FsSpacing.lg]). */
    val edgeMargin: Dp = 16.dp,
    /** At least this between the stick's zone and the buttons ([FsSpacing.xl]). */
    val groupGap: Dp = 24.dp,
    /** The stick's zone takes at most this share of the safe width and height, and these sizes. */
    val stickZoneShare: Float = 0.42f,
    val stickZoneHeightShare: Float = 0.6f,
    val stickZoneMaxWidth: Dp = 340.dp,
    val stickZoneMaxHeight: Dp = 300.dp,
    /** The pause button's corner (top end), which the buttons stay below. */
    val pauseReserve: Dp = 64.dp,
    /** Where the buttons don't fit, they shrink, but never below this. */
    val minTarget: Dp = 48.dp,
    val ringWidth: Dp = 2.dp,
    val pressedScale: Float = 0.94f,
    /** How far a press lifts a control's opacity (the player's setting at rest) toward fully opaque. */
    val pressedLift: Float = 0.6f,
    val hintMaxWidth: Dp = 420.dp,
)
