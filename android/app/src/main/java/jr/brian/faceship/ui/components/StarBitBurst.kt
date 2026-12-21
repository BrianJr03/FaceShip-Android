package jr.brian.faceship.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.drawscope.translate
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.themeart.SuccessFlourish
import jr.brian.faceship.themeart.successFlourish
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsSky
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlin.random.Random

private const val BURST_SEED = 11
private const val ANGLE_JITTER = 0.35f
private const val REACH_MIN = 0.55f

/** Where the Star Bits rest under reduced motion, as a share of each one's reach. */
private const val RESTING_REACH = 0.6f

/** One Star Bit: its direction in radians and how far of the burst's reach it flies. */
@Immutable
internal data class StarBit(val angle: Float, val reach: Float)

/** The same bits every time, spread evenly around the circle with a little jitter. */
internal fun starBits(count: Int, seed: Int = BURST_SEED): List<StarBit> {
    val random = Random(seed)
    val step = 2f * PI.toFloat() / count.coerceAtLeast(1)
    return List(count) { index ->
        StarBit(
            angle = step * (index + (random.nextFloat() - 0.5f) * ANGLE_JITTER),
            reach = REACH_MIN + (1f - REACH_MIN) * random.nextFloat(),
        )
    }
}

/**
 * A short burst of candy-colored Star Bits from the center, once, for a success moment, in a theme
 * that has one ([FsSky.starBitBurst]). Under reduced motion they only fade out where they rest.
 * Decorative: it takes no input and draws nothing once done. Give it the area to burst in.
 */
@Composable
fun StarBitBurst(modifier: Modifier = Modifier) {
    val sky = FsTheme.sky
    val motion = FsTheme.motion
    val flourish = successFlourish(sky.starBitBurst, motion.reduced)
    if (flourish == SuccessFlourish.None) return
    val star = FsTheme.colors.star
    val bits = remember(sky.starBitCount) { starBits(sky.starBitCount) }
    val progress = remember { Animatable(0f) }
    LaunchedEffect(flourish) {
        progress.animateTo(1f, if (flourish == SuccessFlourish.Burst) motion.burst() else motion.fade())
    }
    Spacer(
        modifier.drawWithCache {
            val sparkle = sparklePath(sky.starBitRadius.toPx())
            val reach = sky.starBitReach.toPx()
            onDrawBehind {
                val p = progress.value
                if (p >= 1f) return@onDrawBehind
                val flown = if (flourish == SuccessFlourish.Burst) p else RESTING_REACH
                val alpha = 1f - p
                bits.forEachIndexed { index, bit ->
                    val distance = reach * bit.reach * flown
                    translate(center.x + cos(bit.angle) * distance, center.y + sin(bit.angle) * distance) {
                        drawPath(sparkle, sparkleColor(sky, index, star), alpha = alpha)
                    }
                }
            }
        },
    )
}

@FsPreviews
@Composable
private fun StarBitBurstPreview() {
    FsTheme(theme = ThemeChoice.Galaxy, reducedMotion = true) {
        StarBitBurst(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .size(FsTheme.sky.starBitReach * 2),
        )
    }
}
