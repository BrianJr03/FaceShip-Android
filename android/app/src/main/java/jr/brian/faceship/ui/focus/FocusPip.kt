package jr.brian.faceship.ui.focus

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import coil3.compose.AsyncImagePainter
import coil3.compose.rememberAsyncImagePainter
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.themeart.ArtLoad
import jr.brian.faceship.ui.components.rememberThemeArtRequest
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** What marks focus beside the ring: nothing, the game's Star Pointer, or the drawn star. */
internal enum class FocusPipLook { None, Art, Star }

/**
 * The pip for a theme that has one ([themeHasPip]): the Star Pointer once its picture [load]s,
 * the drawn star when there is no picture or it can't be read, nothing while it decodes.
 */
internal fun focusPipLook(themeHasPip: Boolean, load: ArtLoad): FocusPipLook = when {
    !themeHasPip -> FocusPipLook.None
    load == ArtLoad.Shown -> FocusPipLook.Art
    load == ArtLoad.Fallback -> FocusPipLook.Star
    else -> FocusPipLook.None
}

/** The pip's turn in degrees at focus [progress]: [turn] as it arrives, none once settled or under [reduced] motion. */
internal fun focusPipTurn(progress: Float, turn: Float, reduced: Boolean): Float =
    if (reduced) 0f else turn * (1f - progress.coerceIn(0f, 1f))

/**
 * The pip's center on a control of [size]: its top end corner, the pip of side [pip] reaching
 * no higher than the ring's outer edge ([ringRoom] above the control), so it needs no more room
 * than the ring and never changes the control's layout or scroll clearance.
 */
internal fun focusPipCenter(size: Size, pip: Float, ringRoom: Float, rtl: Boolean = false): Offset {
    val fromEnd = (size.width - pip).coerceAtLeast(pip / 2f)
    return Offset(x = if (rtl) size.width - fromEnd else fromEnd, y = pip / 2f - ringRoom)
}

/** The ten corners of a five-point star of [radius] centered on the origin, first point up. */
internal fun starPoints(radius: Float, inner: Float = STAR_INNER): List<Offset> = List(STAR_CORNERS) { i ->
    val r = if (i % 2 == 0) radius else radius * inner
    val angle = -PI / 2 + i * PI / (STAR_CORNERS / 2)
    Offset((r * cos(angle)).toFloat(), (r * sin(angle)).toFloat())
}

private fun starPath(radius: Float): Path = Path().apply {
    starPoints(radius).forEachIndexed { i, p -> if (i == 0) moveTo(p.x, p.y) else lineTo(p.x, p.y) }
    close()
}

/**
 * Galaxy's Star Pointer ([FsSky.focusPip]) on the focused control's top end corner, over the ring:
 * the game's picture when the theme has art, else a star in the accent color. It fades in with
 * focus [progress] and turns [FsFocus.pipTurn] as it settles (no turn under reduced motion).
 * Drawn over the control, outside its layout, so hit areas and scroll clearance stay the same.
 */
internal fun Modifier.focusPip(progress: () -> Float): Modifier = composed {
    if (!FsTheme.sky.focusPip) return@composed Modifier
    val focus = FsTheme.focus
    val reduced = FsTheme.motion.reduced
    val accent = FsTheme.colors.accent
    val showing by remember { derivedStateOf { progress() > 0f } }
    val art = if (showing) rememberPipArt(FsTheme.themeArt?.starPointer, focus.pipSize) else null
    val look = focusPipLook(themeHasPip = true, load = art?.load ?: ArtLoad.Waiting)
    drawWithCache {
        val pip = focus.pipSize.toPx()
        val star = starPath(pip / 2f)
        val ringRoom = (focus.ringGap + focus.ringWidth).toPx()
        onDrawWithContent {
            drawContent()
            val p = progress()
            if (p <= 0f || look == FocusPipLook.None) return@onDrawWithContent
            val center = focusPipCenter(size, pip, ringRoom, rtl = layoutDirection == LayoutDirection.Rtl)
            rotate(focusPipTurn(p, focus.pipTurn, reduced), pivot = center) {
                translate(center.x, center.y) {
                    if (look == FocusPipLook.Art && art?.painter != null) {
                        translate(-pip / 2f, -pip / 2f) {
                            with(art.painter) { draw(Size(pip, pip), alpha = p) }
                        }
                    } else {
                        drawPath(star, accent, alpha = p)
                    }
                }
            }
        }
    }
}

private class PipArt(val painter: Painter?, val load: ArtLoad)

/** The Star Pointer at [path] at [side], while the pip shows; the fallback when there is none. */
@Composable
private fun rememberPipArt(path: String?, side: Dp): PipArt {
    if (path == null) return PipArt(painter = null, load = ArtLoad.Fallback)
    val painter = rememberAsyncImagePainter(rememberThemeArtRequest(path, side, side))
    val state by painter.state.collectAsState()
    val load = ArtLoad.of(
        path = path,
        loaded = state is AsyncImagePainter.State.Success,
        failed = state is AsyncImagePainter.State.Error,
    )
    return PipArt(painter, load)
}

private const val STAR_CORNERS = 10
private const val STAR_INNER = 0.45f

@FsPreviews
@Composable
private fun FocusPipPreview() {
    FsTheme(theme = ThemeChoice.Galaxy) {
        val focus = FsTheme.focus
        val shape = FsTheme.shapes.medium
        Box(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            Box(
                modifier = Modifier
                    .focusPip { 1f }
                    .clip(shape)
                    .background(FsTheme.colors.surfaceHigh)
                    .size(width = focus.minTarget * 4, height = focus.minTarget),
            )
        }
    }
}
