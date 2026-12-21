package jr.brian.faceship.ui.components

import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.Painter
import coil3.compose.AsyncImagePainter
import coil3.compose.rememberAsyncImagePainter
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.themeart.ArtLoad
import jr.brian.faceship.themeart.HeroMarkArt
import jr.brian.faceship.themeart.heroMarkArt
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlin.math.PI
import kotlin.math.sin

/**
 * The screen's corner mark: the game's Starship from the theme's art ([FsTheme.themeArt]), else
 * the [PlanetMark], at [scale] of its full size. Give it the corner's placement (alignment,
 * insets, padding) only; each mark sizes itself so it keeps the planet's clearance from the
 * status bar and the content below.
 */
@Composable
fun HeroMark(modifier: Modifier = Modifier, scale: Float = 1f) {
    when (val mark = heroMarkArt(FsTheme.themeArt)) {
        is HeroMarkArt.Ship -> ArtShipMark(path = mark.path, scale = scale, modifier = modifier)
        HeroMarkArt.Planet -> PlanetCornerMark(scale = scale, modifier = modifier)
    }
}

/** The Starship at [path]: nothing while it decodes, the planet if the file is missing or broken. */
@Composable
private fun ArtShipMark(path: String, scale: Float, modifier: Modifier = Modifier) {
    val side = FsTheme.sky.ship * scale
    val painter = rememberAsyncImagePainter(rememberThemeArtRequest(path, side, side))
    val state by painter.state.collectAsState()
    val load = ArtLoad.of(
        path = path,
        loaded = state is AsyncImagePainter.State.Success,
        failed = state is AsyncImagePainter.State.Error,
    )
    when (load) {
        ArtLoad.Shown -> ShipHero(ship = painter, modifier = modifier.size(side))
        ArtLoad.Waiting -> Spacer(modifier = modifier.size(side))
        ArtLoad.Fallback -> PlanetCornerMark(scale = scale, modifier = modifier)
    }
}

@Composable
private fun PlanetCornerMark(scale: Float, modifier: Modifier = Modifier) {
    val planet = FsTheme.sky.planetLarge * scale
    // The planet's empty margins slide past the placement, so the sphere sits where the ship would.
    PlanetMark(
        modifier = modifier
            .offset(x = planet * PLANET_MARGIN_SIDE, y = -planet * PLANET_MARGIN_TOP)
            .size(planet),
    )
}

/**
 * The player's ship ([ship]) over a soft gold halo, bobbing gently while [animated] (the stars'
 * setting, off under reduced motion). Decorative.
 */
@Composable
private fun ShipHero(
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
private fun HeroMarkGalaxyPreview() {
    FsTheme(theme = ThemeChoice.Galaxy) {
        HeroMark(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}
