package jr.brian.faceship.ui.components

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.CachePolicy
import coil3.request.ImageRequest
import coil3.request.bitmapConfig
import coil3.size.Precision
import java.io.File
import jr.brian.faceship.themeart.ArtGround
import jr.brian.faceship.themeart.backdropFor
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsSky
import jr.brian.faceship.ui.theme.FsTheme

/** Prefix of the memory cache keys of pictures from the game files, so [releaseThemeArt] finds them. */
private const val ART_CACHE_KEY = "theme-art:"

/**
 * True inside the top screen's showcase, where Galaxy's [NebulaBackground] draws the game's
 * skybox. The bottom deck and the rail leave it false and stay the plain void.
 */
val LocalShowcaseGround = compositionLocalOf { false }

/**
 * The game's logo from the player's game files for the Loadout game card, in every theme; null
 * (previews, tests, game art off, not built yet) draws the card instead.
 */
val LocalGameLogo = staticCompositionLocalOf<String?> { null }

/**
 * A request for the picture at [path] (from the game files), decoded off the main thread at about
 * [width] by [height]: no disk cache (it already is a file), and [opaque] pictures at 16 bits a
 * pixel. A missing or broken file fails the request, and the caller draws its fallback.
 */
@Composable
fun rememberThemeArtRequest(path: String, width: Dp, height: Dp, opaque: Boolean = false): ImageRequest {
    val context = LocalContext.current
    val density = LocalDensity.current
    val widthPx = with(density) { width.roundToPx() }.coerceAtLeast(1)
    val heightPx = with(density) { height.roundToPx() }.coerceAtLeast(1)
    return remember(context, path, widthPx, heightPx, opaque) {
        ImageRequest.Builder(context)
            .data(File(path))
            .size(widthPx, heightPx)
            .precision(Precision.INEXACT)
            .diskCachePolicy(CachePolicy.DISABLED)
            .memoryCacheKey("$ART_CACHE_KEY$path@${widthPx}x$heightPx")
            .apply { if (opaque) bitmapConfig(Bitmap.Config.RGB_565) }
            .build()
    }
}

/** Drops the game's pictures from the image memory cache (the game is about to take the memory). */
fun releaseThemeArt(context: Context) {
    val cache = SingletonImageLoader.get(context).memoryCache ?: return
    cache.keys.filter { it.key.startsWith(ART_CACHE_KEY) }.forEach(cache::remove)
}

/**
 * The game's skybox under a scrim of the void ([FsSky.backdropScrimAlpha]),
 * when [LocalShowcaseGround] is on and the theme has game art; nothing otherwise. Decorative.
 */
@Composable
fun ShowcaseBackdrop(modifier: Modifier = Modifier) {
    val path = backdropFor(
        ground = if (LocalShowcaseGround.current) ArtGround.Showcase else ArtGround.Deck,
        art = FsTheme.themeArt,
    ) ?: return
    val colors = FsTheme.colors
    val sky = FsTheme.sky
    BoxWithConstraints(modifier = modifier) {
        AsyncImage(
            model = rememberThemeArtRequest(path, maxWidth, maxHeight, opaque = true),
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier.matchParentSize(),
        )
        Box(
            modifier = Modifier
                .matchParentSize()
                .background(colors.background.copy(alpha = sky.backdropScrimAlpha)),
        )
    }
}

@FsPreviews
@Composable
private fun ShowcaseBackdropFallbackPreview() {
    FsTheme {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(FsTheme.sky.planetLarge)
                .background(FsTheme.colors.background),
        ) {
            ShowcaseBackdrop(modifier = Modifier.matchParentSize())
        }
    }
}
