package jr.brian.faceship.deck

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import coil3.compose.AsyncImagePainter
import coil3.compose.rememberAsyncImagePainter
import jr.brian.faceship.R
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.themeart.ArtLoad
import jr.brian.faceship.themeart.ShowcaseHeader
import jr.brian.faceship.themeart.showcaseHeader
import jr.brian.faceship.ui.components.rememberThemeArtRequest
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsSky
import jr.brian.faceship.ui.theme.FsTheme

/** True when the theme opens the Loadout showcase with a [LoadoutHeader]. */
@Composable
internal fun hasLoadoutHeader(): Boolean =
    showcaseHeader(FsTheme.sky.showcaseHeader, FsTheme.themeArt) != ShowcaseHeader.None

/**
 * The top of the Loadout showcase in a theme that has one ([FsSky.showcaseHeader]): the game's
 * logo from the theme's art, else the app name in display type. Either way it reads as the app
 * name to a screen reader.
 */
@Composable
fun LoadoutHeader(modifier: Modifier = Modifier) {
    when (val header = showcaseHeader(FsTheme.sky.showcaseHeader, FsTheme.themeArt)) {
        ShowcaseHeader.None -> Unit
        ShowcaseHeader.AppName -> AppNameTitle(modifier)
        is ShowcaseHeader.Logo -> GameLogo(path = header.path, modifier = modifier)
    }
}

/** The logo at [path]: its height held while it decodes, the app name if the file is missing or broken. */
@Composable
private fun GameLogo(path: String, modifier: Modifier = Modifier) {
    val sky = FsTheme.sky
    val painter = rememberAsyncImagePainter(rememberThemeArtRequest(path, sky.logoMaxWidth, sky.logoHeight))
    val state by painter.state.collectAsState()
    val load = ArtLoad.of(
        path = path,
        loaded = state is AsyncImagePainter.State.Success,
        failed = state is AsyncImagePainter.State.Error,
    )
    val name = stringResource(R.string.app_name)
    when (load) {
        ArtLoad.Shown -> Box(modifier = modifier.fillMaxWidth(), contentAlignment = Alignment.CenterStart) {
            Image(
                painter = painter,
                contentDescription = null,
                contentScale = ContentScale.Fit,
                alignment = Alignment.CenterStart,
                modifier = Modifier
                    .height(sky.logoHeight)
                    .widthIn(max = sky.logoMaxWidth)
                    .semantics {
                        heading()
                        contentDescription = name
                    },
            )
        }
        ArtLoad.Waiting -> Spacer(modifier = modifier.height(sky.logoHeight))
        ArtLoad.Fallback -> AppNameTitle(modifier)
    }
}

@Composable
private fun AppNameTitle(modifier: Modifier = Modifier) {
    Text(
        text = stringResource(R.string.app_name),
        style = FsTheme.typography.display,
        color = FsTheme.colors.textPrimary,
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.sky.logoHeight)
            .semantics { heading() },
    )
}

@FsPreviews
@Composable
private fun LoadoutHeaderGalaxyPreview() {
    FsTheme(theme = ThemeChoice.Galaxy) {
        LoadoutHeader(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}
