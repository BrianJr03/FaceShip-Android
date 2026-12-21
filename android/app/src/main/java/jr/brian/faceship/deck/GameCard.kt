package jr.brian.faceship.deck

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import coil3.compose.AsyncImagePainter
import coil3.compose.rememberAsyncImagePainter
import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.themeart.ArtLoad
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.LocalGameLogo
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.components.PlanetMark
import jr.brian.faceship.ui.components.PlayButton
import jr.brian.faceship.ui.components.rememberThemeArtRequest
import jr.brian.faceship.ui.components.shipKeepOut
import jr.brian.faceship.ui.theme.FsBesideRailPreviews
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val COVER_RATIO = 16f / 9f
private const val TITLE_LINES = 2

/** Below this width (in large planets) the cover shrinks beside the title, with the buttons under them. */
private const val SIDE_BY_SIDE_PLANETS = 3

/** The cover's share of the width in the compact layout. */
private const val COMPACT_COVER_SHARE = 0.4f

/**
 * The top of the Loadout: the base game, whichever mod is focused below. Its cover is the game's
 * logo from the player's own game files ([LocalGameLogo]), else the drawn planet; beside it the
 * title, how many mods are on, Play (focused first through [playFocus]) and Mods, which opens
 * Discover through [onMods]. In a narrow width (beside the rail) the cover shrinks beside the
 * title and the buttons go under them, so Play is on screen without scrolling. The Starship
 * rests clear of it ([shipKeepOut]).
 */
@Composable
fun LoadoutGameCard(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    onMods: () -> Unit,
    playFocus: FocusRequester,
    modifier: Modifier = Modifier,
    logo: String? = LocalGameLogo.current,
) {
    BoxWithConstraints(modifier = modifier.fillMaxWidth().shipKeepOut()) {
        val sideBySide = maxWidth >= FsTheme.sky.planetLarge * SIDE_BY_SIDE_PLANETS
        val actions = @Composable {
            GameCardActions(canPlay = state.setup.complete, onIntent = onIntent, onMods = onMods, playFocus = playFocus)
        }
        if (sideBySide) {
            Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.xl), verticalAlignment = Alignment.CenterVertically) {
                GameCover(logo = logo, modifier = Modifier.weight(1f))
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                    GameFacts(onCount = state.enabledCount, loading = state.loading)
                    actions()
                }
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg), verticalAlignment = Alignment.CenterVertically) {
                    GameCover(logo = logo, modifier = Modifier.weight(COMPACT_COVER_SHARE))
                    GameFacts(
                        onCount = state.enabledCount,
                        loading = state.loading,
                        modifier = Modifier.weight(1f - COMPACT_COVER_SHARE),
                    )
                }
                actions()
            }
        }
    }
}

/** The game's title over how many mods the next Play loads. */
@Composable
private fun GameFacts(onCount: Int, loading: Boolean, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(
            text = stringResource(R.string.loadout_game_title),
            style = FsTheme.typography.display,
            color = FsTheme.colors.textPrimary,
            maxLines = TITLE_LINES,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading() },
        )
        if (!loading) {
            Text(
                text = if (onCount > 0) {
                    pluralStringResource(R.plurals.loadout_mod_count, onCount, onCount)
                } else {
                    stringResource(R.string.loadout_game_no_mods)
                },
                style = FsTheme.typography.label,
                color = if (onCount > 0) FsTheme.colors.success else FsTheme.colors.textSecondary,
            )
        }
    }
}

/** Play, then Mods; Play is where focus starts. */
@Composable
private fun GameCardActions(
    canPlay: Boolean,
    onIntent: (ModsIntent) -> Unit,
    onMods: () -> Unit,
    playFocus: FocusRequester,
    modifier: Modifier = Modifier,
) {
    FlowRow(
        modifier = modifier.padding(top = FsTheme.spacing.md),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        PlayButton(
            onPlay = { onIntent(ModsIntent.Play) },
            enabled = canPlay,
            modifier = if (canPlay) Modifier.focusRequester(playFocus) else Modifier,
        )
        FsButton(
            text = stringResource(R.string.loadout_mods_button),
            onClick = onMods,
            style = FsButtonStyle.Secondary,
        )
    }
}

/**
 * The game's cover: a glass tile with the logo at [logo] fitted inside, or the drawn planet when
 * there is none or it can't be read (nothing while it decodes, so the planet doesn't flash).
 * Decorative: the title is always beside it.
 */
@Composable
fun GameCover(logo: String?, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.large
    Box(
        modifier = modifier
            .aspectRatio(COVER_RATIO)
            .clip(shape)
            .background(colors.glass)
            .border(FsTheme.focus.borderWidth, colors.glassBorder, shape)
            .padding(FsTheme.spacing.lg),
        contentAlignment = Alignment.Center,
    ) {
        if (logo == null) {
            PlanetMark(modifier = Modifier.fillMaxSize())
        } else {
            GameLogo(path = logo, modifier = Modifier.fillMaxSize())
        }
    }
}

@Composable
private fun GameLogo(path: String, modifier: Modifier = Modifier) {
    BoxWithConstraints(modifier = modifier, contentAlignment = Alignment.Center) {
        val painter = rememberAsyncImagePainter(rememberThemeArtRequest(path, maxWidth, maxHeight))
        val state by painter.state.collectAsState()
        val load = ArtLoad.of(
            path = path,
            loaded = state is AsyncImagePainter.State.Success,
            failed = state is AsyncImagePainter.State.Error,
        )
        when (load) {
            ArtLoad.Shown, ArtLoad.Waiting -> Image(
                painter = painter,
                contentDescription = null,
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxSize(),
            )
            ArtLoad.Fallback -> PlanetMark(modifier = Modifier.fillMaxSize())
        }
    }
}

@Composable
private fun previewGameCardState(onCount: Int): ModsUiState = ModsUiState(
    loading = false,
    mods = listOf(R.string.preview_mod_name, R.string.preview_mod_name_2, R.string.preview_mod_name_3)
        .take(onCount)
        .mapIndexed { index, name -> ModItem(stringResource(name), enabled = true, position = index + 1) },
)

@FsPreviews
@Composable
private fun LoadoutGameCardPreview() {
    FsTheme {
        NebulaBackground {
            LoadoutGameCard(
                state = previewGameCardState(onCount = 2),
                onIntent = {},
                onMods = {},
                playFocus = remember { FocusRequester() },
                modifier = Modifier.padding(FsTheme.spacing.xl),
            )
        }
    }
}

@FsBesideRailPreviews
@Composable
private fun LoadoutGameCardCompactPreview() {
    FsTheme {
        NebulaBackground {
            LoadoutGameCard(
                state = previewGameCardState(onCount = 0),
                onIntent = {},
                onMods = {},
                playFocus = remember { FocusRequester() },
                modifier = Modifier.padding(FsTheme.spacing.xl),
            )
        }
    }
}
