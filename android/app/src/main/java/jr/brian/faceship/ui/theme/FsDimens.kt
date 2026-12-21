package jr.brian.faceship.ui.theme

import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Immutable
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** 4/8-based spacing. Related items sit [sm] apart or less; groups get [xl] or more. */
@Immutable
data class FsSpacing(
    val xs: Dp = 4.dp,
    val sm: Dp = 8.dp,
    val md: Dp = 12.dp,
    val lg: Dp = 16.dp,
    val xl: Dp = 24.dp,
    val xxl: Dp = 32.dp,
    val xxxl: Dp = 48.dp,
)

@Immutable
data class FsShapes(
    val small: CornerBasedShape = RoundedCornerShape(8.dp),
    val medium: CornerBasedShape = RoundedCornerShape(14.dp),
    val large: CornerBasedShape = RoundedCornerShape(20.dp),
    val pill: CornerBasedShape = RoundedCornerShape(percent = 50),
)

/** Soft depth: resting cards sit flat on a border; focus lifts. */
@Immutable
data class FsElevation(
    val flat: Dp = 0.dp,
    val raised: Dp = 2.dp,
    val focused: Dp = 10.dp,
    /** Alpha of [FsColors.shadow] for spot and ambient shadows. */
    val shadowAlpha: Float = 0.35f,
)

/**
 * Gamepad focus: an accent ring drawn [ringGap] outside the control (so it stays visible on an
 * accent fill), a raised surface and a slight scale. Sized for couch distance on both Thor screens.
 */
@Immutable
data class FsFocus(
    val ringWidth: Dp = 3.dp,
    val ringGap: Dp = 3.dp,
    val borderWidth: Dp = 1.dp,
    /** Focal controls such as Play. */
    val scaleControl: Float = 1.06f,
    /** Rows and cards, where a big scale would crowd neighbors. */
    val scaleRow: Float = 1.02f,
    val minTarget: Dp = 48.dp,
)
