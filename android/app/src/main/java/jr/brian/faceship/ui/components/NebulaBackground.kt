package jr.brian.faceship.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsSky
import jr.brian.faceship.ui.theme.FsTheme

// Where the two glows sit, as shares of the screen (the second just below the bottom edge).
private val PrimaryGlowAt = Offset(0.82f, 0.12f)
private val SecondaryGlowAt = Offset(0.06f, 1.1f)
private const val SECONDARY_REACH = 0.85f

/**
 * A screen's ground: the void lit by two nebula glows (when [FsSky.nebulaGlow]), in the top
 * screen's showcase the game's skybox when the theme has it ([ShowcaseBackdrop]), a [Starfield] and, with [planet], the [HeroMark] in the bottom end corner clear of the system bars, or
 * wherever the player dragged it ([LocalShipPlacement]). Content gets [FsTheme]'s primary text color.
 */
@Composable
fun NebulaBackground(
    modifier: Modifier = Modifier,
    planet: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val colors = FsTheme.colors
    val sky = FsTheme.sky
    val drag = rememberShipDrag()
    val onShipMoved = rememberShipOnMoved()
    val keepOut = remember { ShipKeepOut() }
    Box(
        modifier = modifier
            .then(if (planet) Modifier.shipDragGesture(drag, onShipMoved) else Modifier)
            .background(colors.background)
            .drawWithCache {
                val reach = size.maxDimension * sky.nebulaReach
                val primary = Brush.radialGradient(
                    colors = listOf(colors.nebulaPrimary, Color.Transparent),
                    center = Offset(size.width * PrimaryGlowAt.x, size.height * PrimaryGlowAt.y),
                    radius = reach,
                )
                val secondary = Brush.radialGradient(
                    colors = listOf(colors.nebulaSecondary, Color.Transparent),
                    center = Offset(size.width * SecondaryGlowAt.x, size.height * SecondaryGlowAt.y),
                    radius = reach * SECONDARY_REACH,
                )
                onDrawBehind {
                    if (sky.nebulaGlow) {
                        drawRect(primary)
                        drawRect(secondary)
                    }
                }
            },
    ) {
        ShowcaseBackdrop(modifier = Modifier.matchParentSize())
        Starfield(modifier = Modifier.matchParentSize())
        if (planet) {
            ShipLayer(drag = drag, keepOut = keepOut, modifier = Modifier.matchParentSize())
        }
        // A ground drawn inside this one sits on the skybox already.
        CompositionLocalProvider(
            LocalContentColor provides colors.textPrimary,
            LocalShowcaseGround provides false,
            LocalShipKeepOut provides keepOut.takeIf { planet },
        ) {
            content()
        }
    }
}

@FsPreviews
@Composable
private fun NebulaBackgroundPreview() {
    FsTheme {
        NebulaBackground(
            planet = true,
            modifier = Modifier
                .fillMaxWidth()
                .height(FsTheme.sky.planetLarge * 2),
        ) {
            EmptyState(
                title = stringResource(R.string.preview_empty_title),
                message = stringResource(R.string.preview_empty_message),
                modifier = Modifier.align(Alignment.Center),
            )
        }
    }
}
