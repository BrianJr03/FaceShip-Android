package jr.brian.faceship.ui.theme

import android.animation.ValueAnimator
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.FastOutSlowInEasing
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
 */
@Immutable
data class FsMotion(
    val reduced: Boolean,
    val durationShort: Int = 100,
    val durationMedium: Int = 180,
    val durationLong: Int = 320,
    /** One slow ambient cycle, such as the starfield's twinkle. */
    val durationAmbient: Int = 8000,
    val standard: Easing = FastOutSlowInEasing,
    val emphasized: Easing = CubicBezierEasing(0.2f, 0f, 0f, 1f),
) {
    /** Focus in and out: quick enough to keep up with a held D-pad. */
    fun <T> focus(): AnimationSpec<T> = spec(durationMedium, emphasized)

    /** Color and content changes inside a control. */
    fun <T> state(): AnimationSpec<T> = spec(durationShort, standard)

    /** Entering content and success moments. */
    fun <T> enter(): AnimationSpec<T> = spec(durationLong, emphasized)

    /** False under reduced motion: callers then skip the ambient animation entirely (no frames). */
    val ambientEnabled: Boolean get() = !reduced

    /** A slow endless 0..1 cycle for ambient effects. Only use it while [ambientEnabled]. */
    fun ambient(): InfiniteRepeatableSpec<Float> = infiniteRepeatable(
        animation = tween(durationMillis = durationAmbient, easing = LinearEasing),
        repeatMode = RepeatMode.Restart,
    )

    private fun <T> spec(duration: Int, easing: Easing): AnimationSpec<T> =
        if (reduced) snap() else tween(durationMillis = duration, easing = easing)

    companion object {
        /** False when the user (or a test harness) turned animations off. */
        fun systemReduced(): Boolean = !ValueAnimator.areAnimatorsEnabled()
    }
}
