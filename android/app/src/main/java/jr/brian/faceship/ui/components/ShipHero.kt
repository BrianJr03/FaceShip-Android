package jr.brian.faceship.ui.components

import android.annotation.SuppressLint
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.imageResource
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.PI
import kotlin.math.sin

/**
 * The ship's picture from the player's game files, or null when make-icon.sh has not made it
 * (a fresh clone, or a checkout without the game).
 */
@SuppressLint("DiscouragedApi") // The resource exists only in builds made after make-icon.sh, so it has no R field.
@Composable
fun rememberShipPainter(): Painter? {
    val resources = LocalResources.current
    val packageName = LocalContext.current.packageName
    val id = remember(resources, packageName) { resources.getIdentifier("ship_hero", "drawable", packageName) }
    if (id == 0) return null
    val bitmap = ImageBitmap.imageResource(id)
    return remember(bitmap) { BitmapPainter(bitmap, filterQuality = FilterQuality.High) }
}

/**
 * The screen's corner mark: the player's [ShipHero] when make-icon.sh drew it, else the
 * [PlanetMark], at [scale] of its full size. Give it the corner's placement (alignment, insets,
 * padding) only; each mark sizes itself so it keeps the planet's clearance from the status bar
 * and the content below.
 */
@Composable
fun HeroMark(modifier: Modifier = Modifier, scale: Float = 1f) {
    val sky = FsTheme.sky
    val ship = rememberShipPainter()
    if (ship != null) {
        ShipHero(ship = ship, modifier = modifier.size(sky.ship * scale))
    } else {
        val planet = sky.planetLarge * scale
        // The planet's empty margins slide past the placement, so the sphere sits where the ship would.
        PlanetMark(
            modifier = modifier
                .offset(x = planet * PLANET_MARGIN_SIDE, y = -planet * PLANET_MARGIN_TOP)
                .size(planet),
        )
    }
}

/**
 * The player's ship ([ship]) over a soft gold halo, bobbing gently while [animated] (the stars'
 * setting, off under reduced motion). Decorative.
 */
@Composable
fun ShipHero(
    ship: Painter,
    modifier: Modifier = Modifier,
    animated: Boolean = FsTheme.motion.starsMove,
) {
    val motion = FsTheme.motion
    val sky = FsTheme.sky
    val glow = FsTheme.colors.accentFill
    val transition = if (animated && motion.ambientEnabled) rememberInfiniteTransition(label = "ship") else null
    val bob: State<Float>? = transition?.animateFloat(0f, 1f, motion.ambient(), label = "shipBob")
    Box(
        modifier = modifier.drawBehind {
            val radius = size.minDimension * sky.shipGlowReach
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(glow.copy(alpha = sky.shipGlowAlpha), Color.Transparent),
                    center = center,
                    radius = radius,
                ),
                radius = radius,
            )
        },
    ) {
        Image(
            painter = ship,
            contentDescription = null,
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    translationY = bob?.let { sin(it.value * 2f * PI.toFloat()) * sky.shipBob.toPx() } ?: 0f
                },
        )
    }
}

@FsPreviews
@Composable
private fun HeroMarkPreview() {
    FsTheme {
        HeroMark(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun HeroMarkSmallPreview() {
    FsTheme {
        HeroMark(
            scale = FsTheme.sky.shipScaleSmall,
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun ShipHeroPreview() {
    FsTheme {
        val ship = rememberShipPainter() ?: return@FsTheme
        ShipHero(
            ship = ship,
            animated = false,
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl)
                .size(FsTheme.sky.ship),
        )
    }
}
