package jr.brian.faceship.ui.theme

import android.content.res.Configuration
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.tooling.preview.Preview
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.themeart.ThemeArt

val LocalFsColors = staticCompositionLocalOf { DarkFsColors }
val LocalFsTypography = staticCompositionLocalOf { DefaultFsTypography }
val LocalFsSpacing = staticCompositionLocalOf { FsSpacing() }
val LocalFsShapes = staticCompositionLocalOf { FsShapes() }
val LocalFsElevation = staticCompositionLocalOf { FsElevation() }
val LocalFsFocus = staticCompositionLocalOf { FsFocus() }
val LocalFsMotion = staticCompositionLocalOf { FsMotion(reduced = false) }
val LocalFsSky = staticCompositionLocalOf { FsSky() }
val LocalFsTouchControls = staticCompositionLocalOf { FsTouchControls() }

/**
 * The Galaxy theme's pictures from the player's game files; null in every other theme, while the
 * player has game art off, before it is built, and in previews, tests and the theme gallery.
 * Everything that draws from it has a drawn fallback.
 */
val LocalFsThemeArt = staticCompositionLocalOf<ThemeArt?> { null }

/**
 * The app theme. FaceShip components read [FsTheme]'s tokens; Material components (Switch, ripple,
 * text defaults) get the same roles through [MaterialTheme]. [theme] picks the colors and sky;
 * shapes, spacing, type and motion are the same in every theme so layouts never shift.
 * [themeArt] reaches [LocalFsThemeArt] in Galaxy only; [starPointer] false turns off Galaxy's focus pip.
 */
@Composable
fun FsTheme(
    theme: ThemeChoice = ThemeChoice.Observatory,
    darkTheme: Boolean = isSystemInDarkTheme(),
    reducedMotion: Boolean = FsMotion.systemReduced(),
    animateStars: Boolean = true,
    themeArt: ThemeArt? = null,
    starPointer: Boolean = true,
    content: @Composable () -> Unit,
) {
    val colors = fsColorsFor(theme, darkTheme)
    val sky = fsSkyFor(theme, starPointer)
    val shapes = remember { FsShapes() }
    val motion = remember(reducedMotion, animateStars) { FsMotion(reduced = reducedMotion, animateStars = animateStars) }
    CompositionLocalProvider(
        LocalFsColors provides colors,
        LocalFsTypography provides DefaultFsTypography,
        LocalFsShapes provides shapes,
        LocalFsMotion provides motion,
        LocalFsSky provides sky,
        LocalFsThemeArt provides themeArt.takeIf { theme == ThemeChoice.Galaxy },
    ) {
        MaterialTheme(
            colorScheme = remember(colors) { colors.toMaterial() },
            typography = remember { DefaultFsTypography.toMaterial() },
            shapes = remember(shapes) { shapes.toMaterial() },
            content = content,
        )
    }
}

object FsTheme {
    val colors: FsColors
        @Composable @ReadOnlyComposable get() = LocalFsColors.current
    val typography: FsTypography
        @Composable @ReadOnlyComposable get() = LocalFsTypography.current
    val spacing: FsSpacing
        @Composable @ReadOnlyComposable get() = LocalFsSpacing.current
    val shapes: FsShapes
        @Composable @ReadOnlyComposable get() = LocalFsShapes.current
    val elevation: FsElevation
        @Composable @ReadOnlyComposable get() = LocalFsElevation.current
    val focus: FsFocus
        @Composable @ReadOnlyComposable get() = LocalFsFocus.current
    val motion: FsMotion
        @Composable @ReadOnlyComposable get() = LocalFsMotion.current
    val sky: FsSky
        @Composable @ReadOnlyComposable get() = LocalFsSky.current
    val touchControls: FsTouchControls
        @Composable @ReadOnlyComposable get() = LocalFsTouchControls.current
    val themeArt: ThemeArt?
        @Composable @ReadOnlyComposable get() = LocalFsThemeArt.current
}

/** Light, dark, and dark at a large font scale. */
@Preview(name = "Light", uiMode = Configuration.UI_MODE_NIGHT_NO, showBackground = true)
@Preview(name = "Dark", uiMode = Configuration.UI_MODE_NIGHT_YES, showBackground = true)
@Preview(name = "Dark, large font", uiMode = Configuration.UI_MODE_NIGHT_YES, fontScale = 1.5f, showBackground = true)
annotation class FsPreviews

/** The single screen on the Thor's top screen (832 x 468 dp), light and dark. */
@Preview(name = "Light, single screen", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 832, heightDp = 468, showBackground = true)
@Preview(name = "Dark, single screen", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 832, heightDp = 468, showBackground = true)
annotation class FsSingleScreenPreviews

/** The showcase's width beside the rail on the Thor's top screen, light and dark. */
@Preview(name = "Light, beside the rail", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 511, heightDp = 468, showBackground = true)
@Preview(name = "Dark, beside the rail", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 511, heightDp = 468, showBackground = true)
@Preview(
    name = "Dark, beside the rail, large font",
    uiMode = Configuration.UI_MODE_NIGHT_YES,
    widthDp = 511,
    heightDp = 468,
    fontScale = 1.5f,
    showBackground = true,
)
annotation class FsBesideRailPreviews

/** The single screen's rail on the Thor's top screen at its narrowest (320 x 468 dp), light and dark. */
@Preview(name = "Light, rail", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 320, heightDp = 468, showBackground = true)
@Preview(name = "Dark, rail", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 320, heightDp = 468, showBackground = true)
annotation class FsRailPreviews

/**
 * One screen held upright, the showcase over the deck: a 411 x 914 dp phone, a small 360 x 640 dp
 * one, and the phone at a 2.0x font, light and dark.
 */
@Preview(name = "Light, phone upright", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 411, heightDp = 914, showBackground = true)
@Preview(name = "Dark, phone upright", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 411, heightDp = 914, showBackground = true)
@Preview(name = "Light, small phone", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 360, heightDp = 640, showBackground = true)
@Preview(name = "Dark, small phone", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 360, heightDp = 640, showBackground = true)
@Preview(
    name = "Light, phone upright, 2.0x font",
    uiMode = Configuration.UI_MODE_NIGHT_NO,
    widthDp = 411,
    heightDp = 914,
    fontScale = 2f,
    showBackground = true,
)
@Preview(
    name = "Dark, phone upright, 2.0x font",
    uiMode = Configuration.UI_MODE_NIGHT_YES,
    widthDp = 411,
    heightDp = 914,
    fontScale = 2f,
    showBackground = true,
)
annotation class FsStackedPreviews

/** The bottom screen's deck on the Thor (538 x 468 dp), light and dark. */
@Preview(name = "Light, deck", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 538, heightDp = 468, showBackground = true)
@Preview(name = "Dark, deck", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 538, heightDp = 468, showBackground = true)
annotation class FsDeckPreviews

private fun FsColors.toMaterial(): ColorScheme {
    val base = if (isDark) darkColorScheme() else lightColorScheme()
    return base.copy(
        primary = accentFill,
        onPrimary = onAccent,
        primaryContainer = surfaceHigh,
        onPrimaryContainer = textPrimary,
        secondary = textSecondary,
        onSecondary = surface,
        background = background,
        onBackground = textPrimary,
        surface = surface,
        onSurface = textPrimary,
        surfaceVariant = surfaceHigh,
        onSurfaceVariant = textSecondary,
        surfaceContainerLowest = background,
        surfaceContainerLow = surface,
        surfaceContainer = surface,
        surfaceContainerHigh = surfaceHigh,
        surfaceContainerHighest = surfaceHigh,
        outline = border,
        outlineVariant = glassBorder,
        error = danger,
        onError = surface,
    )
}

private fun FsTypography.toMaterial(): Typography = Typography(
    displaySmall = display,
    headlineSmall = display,
    titleLarge = title,
    titleMedium = title,
    bodyLarge = body,
    bodyMedium = body,
    labelLarge = label,
    labelMedium = label,
)

private fun FsShapes.toMaterial(): Shapes = Shapes(
    small = small,
    medium = medium,
    large = large,
)
