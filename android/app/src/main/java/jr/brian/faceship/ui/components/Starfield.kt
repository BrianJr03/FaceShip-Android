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

/** Brightness of a twinkling star at [cycle] (0..1): full at its phase, dimmed by [depth] halfway. */
internal fun twinkleAlpha(alpha: Float, phase: Float, cycle: Float, depth: Float): Float {
    val wave = 0.5f - 0.5f * cos(2f * PI.toFloat() * (cycle + phase))
    return alpha * (1f - depth * wave)
}

/**
 * A quiet field of seeded stars and a few sparkles, drawn in one pass. With [twinkle] some stars
 * slowly pulse; under reduced motion they hold still and no frames are scheduled.
 */
@Composable
fun Starfield(
    modifier: Modifier = Modifier,
    twinkle: Boolean = false,
    seed: Int = DEFAULT_SEED,
) {
    val sky = FsTheme.sky
    val color = FsTheme.colors.star
    val motion = FsTheme.motion
    val stars = remember(seed, sky) { seededStars(seed, sky) }
    val cycle: State<Float>? = if (twinkle && motion.ambientEnabled) {
        rememberInfiniteTransition(label = "twinkle")
            .animateFloat(initialValue = 0f, targetValue = 1f, animationSpec = motion.ambient(), label = "twinkleCycle")
    } else {
        null
    }
    Spacer(
        modifier.drawWithCache {
            val minRadius = sky.starRadiusMin.toPx()
            val maxRadius = sky.starRadiusMax.toPx()
            val sparkle = sparklePath(sky.sparkleRadius.toPx())
            onDrawBehind {
                val now = cycle?.value
                stars.forEach { star ->
                    val alpha = if (now != null && star.twinkles) {
                        twinkleAlpha(star.alpha, star.phase, now, sky.twinkleDepth)
                    } else {
                        star.alpha
                    }
                    val center = Offset(star.x * size.width, star.y * size.height)
                    if (star.sparkle) {
                        translate(center.x, center.y) { drawPath(sparkle, color, alpha = alpha) }
                    } else {
                        drawCircle(color, radius = lerp(minRadius, maxRadius, star.size), center = center, alpha = alpha)
                    }
                }
            }
        },
    )
}

/** A four-point star centered on the origin. */
private fun sparklePath(radius: Float): Path {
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
