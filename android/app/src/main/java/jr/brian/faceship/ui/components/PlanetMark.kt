package jr.brian.faceship.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

// Proportions of the mark, as shares of its size (from the design's 600-unit drawing).
private const val SPHERE_RADIUS = 0.275f
private const val RING_RADIUS_X = 0.475f
private const val RING_RADIUS_Y = 0.107f
private const val RING_STROKE = 0.012f
private const val RING_TILT = -18f
private const val RING_BACK_ALPHA = 0.28f
private const val RING_FRONT_ALPHA = 0.7f
private const val SHINE_X = -0.36f
private const val SHINE_Y = -0.4f
private const val SHINE_RADIUS = 1.5f
private const val SHINE_STOP = 0.6f

/** Empty share of the mark's box above the sphere, and past the ring's tips at the sides. */
internal const val PLANET_MARGIN_TOP = 0.5f - SPHERE_RADIUS
internal const val PLANET_MARGIN_SIDE = 0.04f

/**
 * The app's ringed planet: a lit gradient sphere inside a tilted gold ring whose near half passes
 * in front. Decorative, drawn in one pass; it fills the smaller side of its bounds.
 */
@Composable
fun PlanetMark(modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Spacer(
        modifier.drawWithCache {
            val side = size.minDimension
            val center = Offset(size.width / 2f, size.height / 2f)
            val radius = side * SPHERE_RADIUS
            val sphere = Brush.linearGradient(
                colors = listOf(colors.planetLight, colors.planetMid, colors.planetDark),
                start = center - Offset(radius, radius),
                end = center + Offset(radius, radius),
            )
            val shine = Brush.radialGradient(
                0f to colors.planetHighlight,
                SHINE_STOP to Color.Transparent,
                center = center + Offset(radius * SHINE_X, radius * SHINE_Y),
                radius = radius * SHINE_RADIUS,
            )
            val ringSize = Size(side * RING_RADIUS_X * 2f, side * RING_RADIUS_Y * 2f)
            val ringTopLeft = center - Offset(ringSize.width / 2f, ringSize.height / 2f)
            val ring = Stroke(width = side * RING_STROKE, cap = StrokeCap.Round)
            onDrawBehind {
                rotate(RING_TILT, center) {
                    drawOval(colors.accent, ringTopLeft, ringSize, alpha = RING_BACK_ALPHA, style = ring)
                }
                drawCircle(sphere, radius, center)
                drawCircle(shine, radius, center)
                rotate(RING_TILT, center) {
                    drawArc(
                        color = colors.accent,
                        startAngle = 0f,
                        sweepAngle = 180f,
                        useCenter = false,
                        topLeft = ringTopLeft,
                        size = ringSize,
                        alpha = RING_FRONT_ALPHA,
                        style = ring,
                    )
                }
            }
        },
    )
}

@FsPreviews
@Composable
private fun PlanetMarkPreview() {
    FsTheme {
        PlanetMark(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .size(FsTheme.sky.planetLarge),
        )
    }
}
