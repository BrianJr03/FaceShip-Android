package jr.brian.faceship.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import jr.brian.faceship.R

/** Four sizes, two weights. [display] is for the one focal thing on a screen (Play, a big value). */
@Immutable
data class FsTypography(
    val display: TextStyle,
    val title: TextStyle,
    val body: TextStyle,
    val label: TextStyle,
)

private val Regular = FontWeight.SemiBold
private val Strong = FontWeight.ExtraBold

/**
 * Nunito (SIL OFL 1.1, license in assets/licenses/nunito-OFL.txt), from google/fonts at commit
 * 8b0a1d0f. One variable file, pinned to the two weights the scale uses.
 */
@OptIn(ExperimentalTextApi::class)
private val Nunito = FontFamily(
    Font(R.font.nunito, Regular, variationSettings = FontVariation.Settings(FontVariation.weight(Regular.weight))),
    Font(R.font.nunito, Strong, variationSettings = FontVariation.Settings(FontVariation.weight(Strong.weight))),
)

val DefaultFsTypography = FsTypography(
    display = TextStyle(fontFamily = Nunito, fontSize = 34.sp, lineHeight = 40.sp, fontWeight = Strong, letterSpacing = 0.sp),
    title = TextStyle(fontFamily = Nunito, fontSize = 20.sp, lineHeight = 26.sp, fontWeight = Strong),
    body = TextStyle(fontFamily = Nunito, fontSize = 16.sp, lineHeight = 22.sp, fontWeight = Regular),
    label = TextStyle(fontFamily = Nunito, fontSize = 13.sp, lineHeight = 18.sp, fontWeight = Strong, letterSpacing = 0.4.sp),
)
