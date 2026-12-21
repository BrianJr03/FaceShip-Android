package jr.brian.faceship.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver

/**
 * Color roles for the Observatory look: a void ground lit by two nebula glows, glass panels, and
 * star gold as the only accent (Play, the active mod, focus). [danger], [warning], [success] and
 * [info] only for states that mean it.
 */
@Immutable
data class FsColors(
    val background: Color,
    /** Nebula glows over [background]; text must stay readable on them at full strength. */
    val nebulaPrimary: Color,
    val nebulaSecondary: Color,
    val star: Color,
    /** Opaque panels (dialogs, report text) where glass would let the sky through. */
    val surface: Color,
    val surfaceHigh: Color,
    val border: Color,
    /** Translucent panel fill over the sky, and its raised (focused, selected) step. */
    val glass: Color,
    val glassHigh: Color,
    val glassBorder: Color,
    /** Gold as a foreground on the ground: indicators, progress, the active-mod mark, eyebrow text. */
    val accent: Color,
    /** Gold fills, a vertical gradient from [accentFillHigh] down to [accentFill]. */
    val accentFill: Color,
    val accentFillHigh: Color,
    /** Top of the gradient while focused, so a filled control still reads as focused. */
    val accentFillFocused: Color,
    val onAccent: Color,
    val focusRing: Color,
    /** Warm glow behind the focused control. */
    val focusGlow: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    /** Hints and disabled text only; below body contrast on purpose. */
    val textTertiary: Color,
    val danger: Color,
    val warning: Color,
    val success: Color,
    val info: Color,
    /** Tint of soft shadows, so depth never reads as harsh gray on color. */
    val shadow: Color,
    /** The planet mark's sphere, lit from the top start. */
    val planetLight: Color,
    val planetMid: Color,
    val planetDark: Color,
    val planetHighlight: Color,
    val isDark: Boolean,
)

val DarkFsColors = FsColors(
    background = Color(0xFF070A1A),
    nebulaPrimary = Color(0xFF2B1C63),
    nebulaSecondary = Color(0xFF0C3254),
    star = Color(0xFFFFFFFF),
    surface = Color(0xFF11142B),
    surfaceHigh = Color(0xFF1B1F3D),
    border = Color(0xFF2C3156),
    glass = Color(0x12C8CDFF),
    glassHigh = Color(0x21C8CDFF),
    glassBorder = Color(0x24D2D7FF),
    accent = Color(0xFFFFD36E),
    accentFill = Color(0xFFFFD36E),
    accentFillHigh = Color(0xFFFFE9B0),
    accentFillFocused = Color(0xFFFFF5D9),
    onAccent = Color(0xFF2B1B00),
    focusRing = Color(0xFFFFE9B0),
    focusGlow = Color(0xFFFFD36E),
    textPrimary = Color(0xFFF4F2FF),
    textSecondary = Color(0xFFB3B1DB),
    textTertiary = Color(0xFF77759F),
    danger = Color(0xFFFF8A8A),
    warning = Color(0xFFFFA45C),
    success = Color(0xFF5ADBA0),
    info = Color(0xFF8FB4FF),
    shadow = Color(0xFF02030A),
    planetLight = Color(0xFFFFC59A),
    planetMid = Color(0xFFC2508F),
    planetDark = Color(0xFF2E1660),
    planetHighlight = Color(0x66FFFFFF),
    isDark = true,
)

/** "Daylight sky": the same roles on a pale sky, with a deeper gold where gold is a foreground. */
val LightFsColors = FsColors(
    background = Color(0xFFEEF1FB),
    nebulaPrimary = Color(0xFFDCD0FF),
    nebulaSecondary = Color(0xFFCBE7F7),
    star = Color(0xFF6B67B0),
    surface = Color(0xFFFFFFFF),
    surfaceHigh = Color(0xFFE4E8F6),
    border = Color(0xFFCDD2E8),
    glass = Color(0x99FFFFFF),
    glassHigh = Color(0xD9FFFFFF),
    glassBorder = Color(0x33404A8C),
    accent = Color(0xFF7A4D00),
    accentFill = Color(0xFFF2B740),
    accentFillHigh = Color(0xFFFFD98A),
    accentFillFocused = Color(0xFFFFE9B8),
    onAccent = Color(0xFF2B1B00),
    focusRing = Color(0xFF7A4D00),
    focusGlow = Color(0xFFE0A11B),
    textPrimary = Color(0xFF1A1840),
    textSecondary = Color(0xFF4B4A75),
    textTertiary = Color(0xFF75749A),
    danger = Color(0xFFB3261E),
    warning = Color(0xFFA14E00),
    success = Color(0xFF13703F),
    info = Color(0xFF2F55B8),
    shadow = Color(0xFF2B2470),
    planetLight = Color(0xFFFFD2B0),
    planetMid = Color(0xFFD86FA6),
    planetDark = Color(0xFF5B3A9E),
    planetHighlight = Color(0x80FFFFFF),
    isDark = false,
)

/** An opaque container tinted toward [tone] (status banners), readable with [FsColors.textPrimary]. */
fun FsColors.toneContainer(tone: Color): Color =
    tone.copy(alpha = if (isDark) 0.16f else 0.10f).compositeOver(surface)
