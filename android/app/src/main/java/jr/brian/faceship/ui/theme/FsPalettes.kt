package jr.brian.faceship.ui.theme

import androidx.compose.ui.graphics.Color
import jr.brian.faceship.settings.ThemeChoice

/** "Dawn": a plum night warming to sunrise, rose and amber glows, apricot as the accent. */
val DawnDarkFsColors = FsColors(
    background = Color(0xFF170B14),
    nebulaPrimary = Color(0xFF4A1A36),
    nebulaSecondary = Color(0xFF4A2814),
    star = Color(0xFFFFF1E6),
    surface = Color(0xFF21121C),
    surfaceHigh = Color(0xFF2E1A28),
    border = Color(0xFF4A3043),
    glass = Color(0xD1221320),
    glassHigh = Color(0xE03A2235),
    glassBorder = Color(0x24FFD9C7),
    accent = Color(0xFFFFB58A),
    accentFill = Color(0xFFFFB58A),
    accentFillHigh = Color(0xFFFFD9C2),
    onAccent = Color(0xFF3A1405),
    focusRing = Color(0xFFFFD9C2),
    focusGlow = Color(0xFFFFB58A),
    textPrimary = Color(0xFFFFF1EC),
    textSecondary = Color(0xFFDDB8B8),
    textTertiary = Color(0xFF9E7C84),
    danger = Color(0xFFFF8A8A),
    warning = Color(0xFFFFA45C),
    success = Color(0xFF5ADBA0),
    info = Color(0xFF8FB4FF),
    shadow = Color(0xFF0A0307),
    planetLight = Color(0xFFFFD6A8),
    planetMid = Color(0xFFE0675E),
    planetDark = Color(0xFF4A1638),
    planetHighlight = Color(0x66FFFFFF),
    isDark = true,
)

/** "Dawn" in daylight: peach cream with rose and apricot washes, deep rust where the accent is text. */
val DawnLightFsColors = FsColors(
    background = Color(0xFFFFF4EC),
    nebulaPrimary = Color(0xFFFFDCD6),
    nebulaSecondary = Color(0xFFFFE6C4),
    star = Color(0xFFB0607A),
    surface = Color(0xFFFFFFFF),
    surfaceHigh = Color(0xFFFBE7DF),
    border = Color(0xFFEBCFC6),
    glass = Color(0xD1FFFFFF),
    glassHigh = Color(0xF0FFFFFF),
    glassBorder = Color(0x338C4A40),
    accent = Color(0xFF963210),
    accentFill = Color(0xFFF79A6B),
    accentFillHigh = Color(0xFFFFC6A6),
    onAccent = Color(0xFF3A1405),
    focusRing = Color(0xFF963210),
    focusGlow = Color(0xFFF07A45),
    textPrimary = Color(0xFF2E1420),
    textSecondary = Color(0xFF68404D),
    textTertiary = Color(0xFF9A7A80),
    danger = Color(0xFFB3261E),
    warning = Color(0xFFA14E00),
    success = Color(0xFF13703F),
    info = Color(0xFF2F55B8),
    shadow = Color(0xFF6B2A3A),
    planetLight = Color(0xFFFFE0C2),
    planetMid = Color(0xFFF08A78),
    planetDark = Color(0xFF8E3A5E),
    planetHighlight = Color(0x80FFFFFF),
    isDark = false,
)

/** "Deep space": an ink-blue void with teal and sea-blue glows, aqua as the accent. */
val DeepSpaceDarkFsColors = FsColors(
    background = Color(0xFF03121A),
    nebulaPrimary = Color(0xFF0A3A46),
    nebulaSecondary = Color(0xFF0D2A50),
    star = Color(0xFFE6FFFF),
    surface = Color(0xFF0A1C26),
    surfaceHigh = Color(0xFF112B37),
    border = Color(0xFF1F4452),
    glass = Color(0xD10A1E29),
    glassHigh = Color(0xE0153645),
    glassBorder = Color(0x24C8F5FF),
    accent = Color(0xFF5CE1E6),
    accentFill = Color(0xFF5CE1E6),
    accentFillHigh = Color(0xFFB3F5F2),
    onAccent = Color(0xFF00292D),
    focusRing = Color(0xFFB3F5F2),
    focusGlow = Color(0xFF5CE1E6),
    textPrimary = Color(0xFFEAFBFF),
    textSecondary = Color(0xFFA6C8D2),
    textTertiary = Color(0xFF6A8E99),
    danger = Color(0xFFFF8A8A),
    warning = Color(0xFFFFA45C),
    success = Color(0xFF5ADBA0),
    info = Color(0xFF8FB4FF),
    shadow = Color(0xFF00070B),
    planetLight = Color(0xFFB8F3EE),
    planetMid = Color(0xFF2A8FA8),
    planetDark = Color(0xFF0E2A52),
    planetHighlight = Color(0x66FFFFFF),
    isDark = true,
)

/** "Deep space" in daylight: pale sea glass, deep teal where the accent is text. */
val DeepSpaceLightFsColors = FsColors(
    background = Color(0xFFEAF6F8),
    nebulaPrimary = Color(0xFFC8EDF0),
    nebulaSecondary = Color(0xFFD2E2F8),
    star = Color(0xFF3F7F8C),
    surface = Color(0xFFFFFFFF),
    surfaceHigh = Color(0xFFDCEEF2),
    border = Color(0xFFBFDCE2),
    glass = Color(0xD1FFFFFF),
    glassHigh = Color(0xF0FFFFFF),
    glassBorder = Color(0x33205A66),
    accent = Color(0xFF00616A),
    accentFill = Color(0xFF3CC8CF),
    accentFillHigh = Color(0xFF9BE7EA),
    onAccent = Color(0xFF00292D),
    focusRing = Color(0xFF00616A),
    focusGlow = Color(0xFF1FB5BD),
    textPrimary = Color(0xFF0D2830),
    textSecondary = Color(0xFF3A5862),
    textTertiary = Color(0xFF6C8790),
    danger = Color(0xFFB3261E),
    warning = Color(0xFFA14E00),
    success = Color(0xFF13703F),
    info = Color(0xFF2F55B8),
    shadow = Color(0xFF123F4A),
    planetLight = Color(0xFFC9F5F0),
    planetMid = Color(0xFF3FA9BE),
    planetDark = Color(0xFF235C8A),
    planetHighlight = Color(0x80FFFFFF),
    isDark = false,
)

/**
 * OLED: true black ground with no glow, near-black panels on thin borders, and Observatory's gold.
 * Always dark.
 */
val OledFsColors = FsColors(
    background = Color(0xFF000000),
    nebulaPrimary = Color(0xFF000000),
    nebulaSecondary = Color(0xFF000000),
    star = Color(0xFFFFFFFF),
    surface = Color(0xFF0A0A0C),
    surfaceHigh = Color(0xFF16161A),
    border = Color(0xFF2E2E34),
    glass = Color(0xF00A0A0C),
    glassHigh = Color(0xF51A1A1F),
    glassBorder = Color(0x38FFFFFF),
    accent = Color(0xFFFFD36E),
    accentFill = Color(0xFFFFD36E),
    accentFillHigh = Color(0xFFFFE9B0),
    onAccent = Color(0xFF2B1B00),
    focusRing = Color(0xFFFFE9B0),
    focusGlow = Color(0xFFFFD36E),
    textPrimary = Color(0xFFF5F5F7),
    textSecondary = Color(0xFFB4B4BE),
    textTertiary = Color(0xFF76767E),
    danger = Color(0xFFFF8A8A),
    warning = Color(0xFFFFA45C),
    success = Color(0xFF5ADBA0),
    info = Color(0xFF8FB4FF),
    shadow = Color(0xFF000000),
    planetLight = Color(0xFFFFC59A),
    planetMid = Color(0xFFC2508F),
    planetDark = Color(0xFF2E1660),
    planetHighlight = Color(0x66FFFFFF),
    isDark = true,
)

/** OLED's sky: no glow, and fewer, dimmer stars. */
val OledFsSky = FsSky(
    starCount = 70,
    sparkleCount = 2,
    starAlphaMin = 0.15f,
    starAlphaMax = 0.5f,
    nebulaGlow = false,
)

/**
 * Galaxy: an indigo-violet void with violet and teal nebulas, violet glass on a faint gold edge,
 * and a brighter star gold as the accent. The drawn planet is a grassy world with a red cap.
 * Always dark.
 */
val GalaxyFsColors = FsColors(
    background = Color(0xFF0B0820),
    nebulaPrimary = Color(0xFF3A1A6E),
    nebulaSecondary = Color(0xFF0B3C4C),
    star = Color(0xFFFFF8E6),
    surface = Color(0xFF130E2E),
    surfaceHigh = Color(0xFF1F1745),
    border = Color(0xFF372C68),
    glass = Color(0xD1150F33),
    glassHigh = Color(0xE0271D57),
    glassBorder = Color(0x33FFD23F),
    accent = Color(0xFFFFD23F),
    accentFill = Color(0xFFFFD23F),
    accentFillHigh = Color(0xFFFFE98C),
    onAccent = Color(0xFF3A2300),
    focusRing = Color(0xFFFFE98C),
    focusGlow = Color(0xFFFFD23F),
    textPrimary = Color(0xFFF6F2FF),
    textSecondary = Color(0xFFBFB6E6),
    textTertiary = Color(0xFF7D74A3),
    danger = Color(0xFFFF8A8A),
    warning = Color(0xFFFFA45C),
    success = Color(0xFF5ADBA0),
    info = Color(0xFF8FB4FF),
    shadow = Color(0xFF05030F),
    planetLight = Color(0xFFE8493A),
    planetMid = Color(0xFF4FBF4A),
    planetDark = Color(0xFF1B5A2A),
    planetHighlight = Color(0x66FFFFFF),
    isDark = true,
)

/**
 * Galaxy's sky: a few more sparkles, each a candy color in turn, the logo header and the Star Bit
 * burst.
 */
val GalaxyFsSky = FsSky(
    sparkleCount = 10,
    showcaseHeader = true,
    starBitBurst = true,
    focusPip = true,
    sparkleColors = listOf(
        Color(0xFFFF7EC7),
        Color(0xFF6FD3FF),
        Color(0xFF8CF27A),
        Color(0xFFFFE45C),
        Color(0xFFB993FF),
    ),
)

/** [theme]'s colors in the system's [dark] mode; an always-dark theme ignores it. */
fun fsColorsFor(theme: ThemeChoice, dark: Boolean): FsColors = when (theme) {
    ThemeChoice.Observatory -> if (dark) DarkFsColors else LightFsColors
    ThemeChoice.Dawn -> if (dark) DawnDarkFsColors else DawnLightFsColors
    ThemeChoice.DeepSpace -> if (dark) DeepSpaceDarkFsColors else DeepSpaceLightFsColors
    ThemeChoice.Oled -> OledFsColors
    ThemeChoice.Galaxy -> GalaxyFsColors
}

private val DefaultFsSky = FsSky()

private val GalaxyNoPointerFsSky = GalaxyFsSky.copy(focusPip = false)

/** [theme]'s sky; [starPointer] false (the player's "Star Pointer on focus" setting) drops the focus pip. */
fun fsSkyFor(theme: ThemeChoice, starPointer: Boolean = true): FsSky = when (theme) {
    ThemeChoice.Oled -> OledFsSky
    ThemeChoice.Galaxy -> if (starPointer) GalaxyFsSky else GalaxyNoPointerFsSky
    else -> DefaultFsSky
}
