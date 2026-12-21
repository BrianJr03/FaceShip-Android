package jr.brian.faceship.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver

/**
 * Color roles. Mostly neutral: [accent] is kept for the primary action and the focused control;
 * [danger], [warning] and [success] only for states that mean it.
 */
@Immutable
data class FsColors(
    val background: Color,
    val surface: Color,
    val surfaceHigh: Color,
    val border: Color,
    val accent: Color,
    /** Accent fill while focused: a step brighter so a filled control still reads as focused. */
    val accentFocused: Color,
    val onAccent: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    /** Hints and disabled text only; below body contrast on purpose. */
    val textTertiary: Color,
    val danger: Color,
    val warning: Color,
    val success: Color,
    /** Tint of soft shadows, so depth never reads as harsh gray on color. */
    val shadow: Color,
    val isDark: Boolean,
)

val DarkFsColors = FsColors(
    background = Color(0xFF0B0D13),
    surface = Color(0xFF151924),
    surfaceHigh = Color(0xFF1F2433),
    border = Color(0xFF2B3144),
    accent = Color(0xFF7FA6FF),
    accentFocused = Color(0xFFA9C3FF),
    onAccent = Color(0xFF0A1330),
    textPrimary = Color(0xFFEEF1F7),
    textSecondary = Color(0xFFA3AABB),
    textTertiary = Color(0xFF6E7588),
    danger = Color(0xFFFF7A7A),
    warning = Color(0xFFFFC65C),
    success = Color(0xFF5AD493),
    shadow = Color(0xFF000000),
    isDark = true,
)

val LightFsColors = FsColors(
    background = Color(0xFFF3F5FA),
    surface = Color(0xFFFFFFFF),
    surfaceHigh = Color(0xFFE9EDF6),
    border = Color(0xFFD3D9E6),
    accent = Color(0xFF2C58D6),
    accentFocused = Color(0xFF1C44B8),
    onAccent = Color(0xFFFFFFFF),
    textPrimary = Color(0xFF11141C),
    textSecondary = Color(0xFF4A5164),
    textTertiary = Color(0xFF6F7689),
    danger = Color(0xFFC0292F),
    warning = Color(0xFF9A5B00),
    success = Color(0xFF15703E),
    shadow = Color(0xFF1C2A55),
    isDark = false,
)

/** An opaque container tinted toward [tone] (status banners), readable with [FsColors.textPrimary]. */
fun FsColors.toneContainer(tone: Color): Color =
    tone.copy(alpha = if (isDark) 0.16f else 0.10f).compositeOver(surface)
