package jr.brian.faceship.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

// Where the two glows sit, as shares of the screen (the second just below the bottom edge).
private val PrimaryGlowAt = Offset(0.82f, 0.12f)
private val SecondaryGlowAt = Offset(0.06f, 1.1f)
private const val SECONDARY_REACH = 0.85f

/**
 * A screen's ground: the void lit by two nebula glows, a [Starfield] and, with [planet], the
 * [PlanetMark] tucked into the top end corner, its sphere clear of the system bars. Content gets [FsTheme]'s primary text color.
 */
@Composable
fun NebulaBackground(
    modifier: Modifier = Modifier,
    planet: Boolean = false,
    twinkle: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val colors = FsTheme.colors
    val sky = FsTheme.sky
    Box(
        modifier = modifier
            .background(colors.background)
            .drawWithCache {
                val reach = size.maxDimension * sky.nebulaReach
                val primary = Brush.radialGradient(
                    colors = listOf(colors.nebulaPrimary, Color.Transparent),
                    center = Offset(size.width * PrimaryGlowAt.x, size.height * PrimaryGlowAt.y),
                    radius = reach,
                )
                val secondary = Brush.radialGradient(
                    colors = listOf(colors.nebulaSecondary, Color.Transparent),
                    center = Offset(size.width * SecondaryGlowAt.x, size.height * SecondaryGlowAt.y),
                    radius = reach * SECONDARY_REACH,
                )
                onDrawBehind {
                    drawRect(primary)
                    drawRect(secondary)
                }
            },
    ) {
        Starfield(modifier = Modifier.matchParentSize(), twinkle = twinkle)
        if (planet) {
            // The box's empty margins slide past the insets, so the drawing sits as high and far
            // out as it can while the sphere stays below the status bar and clear of the content.
            PlanetMark(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.End))
                    .padding(top = FsTheme.spacing.sm, end = FsTheme.spacing.sm)
                    .offset(x = sky.planetLarge * PLANET_MARGIN_SIDE, y = -sky.planetLarge * PLANET_MARGIN_TOP)
                    .size(sky.planetLarge),
            )
        }
        CompositionLocalProvider(LocalContentColor provides colors.textPrimary) {
            content()
        }
    }
}

@FsPreviews
@Composable
private fun NebulaBackgroundPreview() {
    FsTheme {
        NebulaBackground(
            planet = true,
            modifier = Modifier
                .fillMaxWidth()
                .height(FsTheme.sky.planetLarge * 2),
        ) {
            EmptyState(
                title = stringResource(R.string.preview_empty_title),
                message = stringResource(R.string.preview_empty_message),
                modifier = Modifier.align(Alignment.Center),
            )
        }
    }
}
