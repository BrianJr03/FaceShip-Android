package jr.brian.faceship.ui.components

import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.util.lerp
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsSky
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.PI
import kotlin.math.cos
import kotlin.random.Random

private const val DEFAULT_SEED = 7
private const val SPARKLE_WAIST = 0.28f

/** Stars bigger than this share of the size range are nearer and drift twice as fast. */
private const val NEAR_SIZE = 0.6f

/** One star, in 0..1 coordinates of the field; [size] picks between the sky's min and max radius. */
@Immutable
internal data class Star(
    val x: Float,
    val y: Float,
    val size: Float,
    val alpha: Float,
    val phase: Float,
    val twinkles: Boolean,
    val sparkle: Boolean,
)

/** The same [seed] always gives the same sky, so stars never jump between screens or recompositions. */
internal fun seededStars(seed: Int, sky: FsSky): List<Star> {
    val random = Random(seed)
    return List(sky.starCount + sky.sparkleCount) { index ->
        Star(
            x = random.nextFloat(),
            y = random.nextFloat(),
            size = random.nextFloat(),
            alpha = lerp(sky.starAlphaMin, sky.starAlphaMax, random.nextFloat()),
            phase = random.nextFloat(),
            twinkles = random.nextFloat() < sky.twinkleShare,
            sparkle = index >= sky.starCount,
        )
    }
}

/** The [sparkle]th sparkle's color: the sky's sparkle colors in turn, or [star] when it has none. */
internal fun sparkleColor(sky: FsSky, sparkle: Int, star: Color): Color =
    if (sky.sparkleColors.isEmpty()) star else sky.sparkleColors[sparkle % sky.sparkleColors.size]

/** Brightness of a twinkling star at [cycle] (0..1): full at its phase, dimmed by [depth] halfway. */
internal fun twinkleAlpha(alpha: Float, phase: Float, cycle: Float, depth: Float): Float {
    val wave = 0.5f - 0.5f * cos(2f * PI.toFloat() * (cycle + phase))
    return alpha * (1f - depth * wave)
}

/**
 * Where a star sits across the field at [cycle] (0..1) of the drift: it moves toward the start by
 * [lanes] whole widths per cycle and wraps, so the loop has no seam.
 */
internal fun driftX(x: Float, cycle: Float, lanes: Int): Float {
    val moved = (x - cycle * lanes) % 1f
    return if (moved < 0f) moved + 1f else moved
}

/**
 * A quiet field of seeded stars and a few sparkles (in the sky's sparkle colors, if it has any),
 * drawn in one pass. While [animated] (by
 * default the player's setting, and never under reduced motion) some stars slowly twinkle and the
 * whole field drifts sideways, nearer stars faster; otherwise it holds still and schedules no frames.
 */
@Composable
fun Starfield(
    modifier: Modifier = Modifier,
    animated: Boolean = FsTheme.motion.starsMove,
    seed: Int = DEFAULT_SEED,
) {
    val sky = FsTheme.sky
    val color = FsTheme.colors.star
    val motion = FsTheme.motion
    val stars = remember(seed, sky) { seededStars(seed, sky) }
    val transition = if (animated && motion.ambientEnabled) rememberInfiniteTransition(label = "stars") else null
    val twinkle: State<Float>? = transition?.animateFloat(0f, 1f, motion.ambient(), label = "twinkleCycle")
    val drift: State<Float>? = transition?.animateFloat(0f, 1f, motion.drift(), label = "driftCycle")
    Spacer(
        modifier.drawWithCache {
            val minRadius = sky.starRadiusMin.toPx()
            val maxRadius = sky.starRadiusMax.toPx()
            val sparkle = sparklePath(sky.sparkleRadius.toPx())
            onDrawBehind {
                val now = twinkle?.value
                val shift = drift?.value ?: 0f
                stars.forEachIndexed { index, star ->
                    val alpha = if (now != null && star.twinkles) {
                        twinkleAlpha(star.alpha, star.phase, now, sky.twinkleDepth)
                    } else {
                        star.alpha
                    }
                    val lanes = if (star.size > NEAR_SIZE) 2 else 1
                    val center = Offset(driftX(star.x, shift, lanes) * size.width, star.y * size.height)
                    if (star.sparkle) {
                        val tint = sparkleColor(sky, index - sky.starCount, color)
                        translate(center.x, center.y) { drawPath(sparkle, tint, alpha = alpha) }
                    } else {
                        drawCircle(color, radius = lerp(minRadius, maxRadius, star.size), center = center, alpha = alpha)
                    }
                }
            }
        },
    )
}

/** A four-point star centered on the origin. */
internal fun sparklePath(radius: Float): Path {
    val waist = radius * SPARKLE_WAIST
    return Path().apply {
        moveTo(0f, -radius)
        lineTo(waist, -waist)
        lineTo(radius, 0f)
        lineTo(waist, waist)
        lineTo(0f, radius)
        lineTo(-waist, waist)
        lineTo(-radius, 0f)
        lineTo(-waist, -waist)
        close()
    }
}

@FsPreviews
@Composable
private fun StarfieldPreview() {
    FsTheme {
        Starfield(
            modifier = Modifier
                .fillMaxWidth()
                .height(FsTheme.sky.planetLarge)
                .background(FsTheme.colors.background),
        )
    }
}
