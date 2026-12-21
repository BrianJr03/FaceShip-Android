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

val LocalFsColors = staticCompositionLocalOf { DarkFsColors }
val LocalFsTypography = staticCompositionLocalOf { DefaultFsTypography }
val LocalFsSpacing = staticCompositionLocalOf { FsSpacing() }
val LocalFsShapes = staticCompositionLocalOf { FsShapes() }
val LocalFsElevation = staticCompositionLocalOf { FsElevation() }
val LocalFsFocus = staticCompositionLocalOf { FsFocus() }
val LocalFsMotion = staticCompositionLocalOf { FsMotion(reduced = false) }
val LocalFsSky = staticCompositionLocalOf { FsSky() }

/**
 * The app theme. FaceShip components read [FsTheme]'s tokens; Material components (Switch, ripple,
 * text defaults) get the same roles through [MaterialTheme].
 */
@Composable
fun FsTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    reducedMotion: Boolean = FsMotion.systemReduced(),
    animateStars: Boolean = true,
    content: @Composable () -> Unit,
) {
    val colors = if (darkTheme) DarkFsColors else LightFsColors
    val shapes = remember { FsShapes() }
    val motion = remember(reducedMotion, animateStars) { FsMotion(reduced = reducedMotion, animateStars = animateStars) }
    CompositionLocalProvider(
        LocalFsColors provides colors,
        LocalFsTypography provides DefaultFsTypography,
        LocalFsShapes provides shapes,
        LocalFsMotion provides motion,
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
}

/** Light, dark, and dark at a large font scale. */
@Preview(name = "Light", uiMode = Configuration.UI_MODE_NIGHT_NO, showBackground = true)
@Preview(name = "Dark", uiMode = Configuration.UI_MODE_NIGHT_YES, showBackground = true)
@Preview(name = "Dark, large font", uiMode = Configuration.UI_MODE_NIGHT_YES, fontScale = 1.5f, showBackground = true)
annotation class FsPreviews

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
