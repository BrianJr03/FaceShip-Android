package jr.brian.faceship.ui.theme

import android.animation.ValueAnimator
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.InfiniteRepeatableSpec
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Immutable

/**
 * Durations and easings. With [reduced] on (system animator scale off), every spec snaps to its
 * end state, infinite animations included: build them from these helpers, never a bare tween.
 * [animateStars] is the player's setting for the background stars.
 */
@Immutable
data class FsMotion(
    val reduced: Boolean,
    val animateStars: Boolean = true,
    val durationShort: Int = 100,
    val durationMedium: Int = 180,
    val durationLong: Int = 320,
    /** One slow ambient cycle, such as the starfield's twinkle. */
    val durationAmbient: Int = 8000,
    /** The background stars' drift: the farthest ones cross the screen once per cycle. */
    val durationDrift: Int = 300_000,
    /** A one-off celebration, such as the Star Bit burst. */
    val durationBurst: Int = 700,
    val standard: Easing = FastOutSlowInEasing,
    val emphasized: Easing = CubicBezierEasing(0.2f, 0f, 0f, 1f),
) {
    /** Focus in and out: quick enough to keep up with a held D-pad. */
    fun <T> focus(): AnimationSpec<T> = spec(durationMedium, emphasized)

    /** Color and content changes inside a control. */
    fun <T> state(): AnimationSpec<T> = spec(durationShort, standard)

    /** Entering content and success moments. */
    fun <T> enter(): AnimationSpec<T> = spec(durationLong, emphasized)

    /** A one-off 0..1 celebration; snaps under reduced motion, so use [fade] there instead. */
    fun burst(): AnimationSpec<Float> = spec(durationBurst, emphasized)

    /** Opacity only, so it runs under reduced motion too: the calm stand-in for movement. */
    fun <T> fade(): FiniteAnimationSpec<T> = tween(durationMillis = durationLong, easing = standard)

    /** False under reduced motion: callers then skip the ambient animation entirely (no frames). */
    val ambientEnabled: Boolean get() = !reduced

    /** The stars twinkle and drift only when the setting is on and the system allows motion. */
    val starsMove: Boolean get() = animateStars && ambientEnabled

    /** A slow endless 0..1 cycle for ambient effects. Only use it while [ambientEnabled]. */
    fun ambient(): InfiniteRepeatableSpec<Float> = loop(durationAmbient)

    /** The stars' drift cycle. Only use it while [starsMove]. */
    fun drift(): InfiniteRepeatableSpec<Float> = loop(durationDrift)

    private fun loop(duration: Int): InfiniteRepeatableSpec<Float> = infiniteRepeatable(
        animation = tween(durationMillis = duration, easing = LinearEasing),
        repeatMode = RepeatMode.Restart,
    )

    private fun <T> spec(duration: Int, easing: Easing): AnimationSpec<T> =
        if (reduced) snap() else tween(durationMillis = duration, easing = easing)

    companion object {
        /** False when the user (or a test harness) turned animations off. */
        fun systemReduced(): Boolean = !ValueAnimator.areAnimatorsEnabled()
    }
}
