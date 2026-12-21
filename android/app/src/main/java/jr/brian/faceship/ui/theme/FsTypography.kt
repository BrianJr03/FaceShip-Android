package jr.brian.faceship.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/** Four sizes, two weights. [display] is for the one focal thing on a screen (Play, a big value). */
@Immutable
data class FsTypography(
    val display: TextStyle,
    val title: TextStyle,
    val body: TextStyle,
    val label: TextStyle,
)

private val Regular = FontWeight.Normal
private val Strong = FontWeight.SemiBold

val DefaultFsTypography = FsTypography(
    display = TextStyle(fontSize = 34.sp, lineHeight = 40.sp, fontWeight = Strong, letterSpacing = 0.5.sp),
    title = TextStyle(fontSize = 20.sp, lineHeight = 26.sp, fontWeight = Strong),
    body = TextStyle(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = Regular),
    label = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = Strong, letterSpacing = 0.4.sp),
)
