package jr.brian.faceship.deck

import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import coil3.compose.AsyncImage
import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.components.PlayButton
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.theme.FsBesideRailPreviews
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val ART_RATIO = 16f / 9f
private const val NAME_LINES = 2

/** Below this width the compact layout puts smaller art beside the name, with Play right under them. */
private const val SIDE_BY_SIDE_PLANETS = 3

/** The art's share of the width in the compact layout. */
private const val COMPACT_ART_SHARE = 0.4f

/**
 * The showcased mod: large art beside its name, load order, author and size when known, and its
 * Riivolution files, over Play (focused first through [playFocus]) and Turn on/Turn off. With no
 * mods, the empty title and message take the details' place. In a narrow width (the single
 * screen beside the rail) the art shrinks beside the name and Play comes before the files, so it
 * is always on screen without scrolling.
 */
@Composable
fun ModShowcaseHero(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    playFocus: FocusRequester,
    modifier: Modifier = Modifier,
    emptyTitle: String = stringResource(R.string.mods_empty_title),
    emptyMessage: String = "",
) {
    val mod = state.showcased
    BoxWithConstraints(modifier = modifier.fillMaxWidth()) {
        val sideBySide = maxWidth >= FsTheme.sky.planetLarge * SIDE_BY_SIDE_PLANETS
        val art = @Composable { artModifier: Modifier ->
            ModArt(name = mod?.name.orEmpty(), thumbnailUrl = mod?.thumbnailUrl, modifier = artModifier)
        }
        val header = @Composable {
            if (mod != null) {
                ModHeader(mod = mod, onCount = state.enabledCount, carrying = state.carrying == mod.name)
            } else {
                EmptyFacts(title = emptyTitle, message = emptyMessage)
            }
        }
        val actions = @Composable {
            HeroActions(state = state, mod = mod, onIntent = onIntent, playFocus = playFocus)
        }
        if (sideBySide) {
            Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.xl), verticalAlignment = Alignment.CenterVertically) {
                art(Modifier.weight(1f))
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                    header()
                    mod?.let { ModFiles(it) }
                    actions()
                }
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg), verticalAlignment = Alignment.CenterVertically) {
                    art(Modifier.weight(COMPACT_ART_SHARE))
                    Box(modifier = Modifier.weight(1f - COMPACT_ART_SHARE)) { header() }
                }
                actions()
                mod?.let { ModFiles(it) }
            }
        }
    }
}

/** Load order, name, author and size, and the carrying note while it is picked up. */
@Composable
private fun ModHeader(mod: ModItem, onCount: Int, carrying: Boolean, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(
            text = loadOrderText(mod, onCount),
            style = FsTheme.typography.label,
            color = if (mod.enabled) FsTheme.colors.success else FsTheme.colors.textSecondary,
        )
        Text(
            text = mod.name,
            style = FsTheme.typography.display,
            color = FsTheme.colors.textPrimary,
            maxLines = NAME_LINES,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading() },
        )
        metaLine(mod)?.let { meta ->
            Text(text = meta, style = FsTheme.typography.body, color = FsTheme.colors.textSecondary)
        }
        if (carrying) {
            Text(
                text = stringResource(R.string.loadout_carrying, mod.name),
                style = FsTheme.typography.label,
                color = FsTheme.colors.accent,
                modifier = Modifier.padding(top = FsTheme.spacing.sm),
            )
        }
    }
}

/** The mod's Riivolution files, or a note that it has none. */
@Composable
private fun ModFiles(mod: ModItem, modifier: Modifier = Modifier) {
    Column(modifier = modifier.padding(top = FsTheme.spacing.sm), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(
            text = stringResource(R.string.bottom_mod_xmls),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
        )
        if (mod.xmls.isEmpty()) {
            Text(
                text = stringResource(R.string.bottom_mod_no_xmls),
                style = FsTheme.typography.body,
                color = FsTheme.colors.textTertiary,
            )
        }
        mod.xmls.forEach { xml ->
            Text(text = xml, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
        }
    }
}

@Composable
private fun EmptyFacts(title: String, message: String, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(
            text = title,
            style = FsTheme.typography.display,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        if (message.isNotEmpty()) {
            Text(text = message, style = FsTheme.typography.body, color = FsTheme.colors.textSecondary)
        }
    }
}

/** Play, then Turn on/Turn off for the showcased mod; Play is where focus starts. */
@Composable
private fun HeroActions(
    state: ModsUiState,
    mod: ModItem?,
    onIntent: (ModsIntent) -> Unit,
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
            enabled = state.gameFilesPresent,
            modifier = Modifier
                .bringIntoViewOnFocus()
                .then(if (state.gameFilesPresent) Modifier.focusRequester(playFocus) else Modifier),
        )
        if (mod != null) {
            FsButton(
                text = stringResource(if (mod.enabled) R.string.loadout_turn_off else R.string.loadout_turn_on),
                onClick = { onIntent(ModsIntent.Toggle(mod.name)) },
                style = FsButtonStyle.Secondary,
                modifier = Modifier.bringIntoViewOnFocus(),
            )
        }
    }
}

/**
 * A mod's picture: its cover at [thumbnailUrl], over a planet-colored gradient tile with the first
 * letter of its [name] that shows while it loads, when it fails, or when there is none.
 * Decorative: the name is always shown next to it.
 */
@Composable
fun ModArt(name: String, thumbnailUrl: String?, modifier: Modifier = Modifier, small: Boolean = false) {
    val colors = FsTheme.colors
    Box(
        modifier = modifier
            .aspectRatio(ART_RATIO)
            .clip(if (small) FsTheme.shapes.small else FsTheme.shapes.large)
            .background(Brush.linearGradient(listOf(colors.planetLight, colors.planetMid, colors.planetDark))),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = name.take(1).uppercase(),
            style = if (small) FsTheme.typography.title else FsTheme.typography.display,
            color = colors.textPrimary,
        )
        if (thumbnailUrl != null) {
            AsyncImage(
                model = thumbnailUrl,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.matchParentSize(),
            )
        }
    }
}

@Composable
private fun loadOrderText(mod: ModItem, onCount: Int): String =
    mod.position?.let { stringResource(R.string.loadout_load_order, it, onCount) }
        ?: stringResource(R.string.loadout_off)

/** "by author · 24 MB", whichever of the two is known; null when neither is. */
@Composable
private fun metaLine(mod: ModItem): String? {
    val context = LocalContext.current
    val parts = listOfNotNull(
        mod.author?.let { stringResource(R.string.loadout_by_author, it) },
        mod.sizeBytes?.let { Formatter.formatShortFileSize(context, it) },
    )
    return if (parts.isEmpty()) null else parts.joinToString(stringResource(R.string.loadout_meta_separator))
}

@FsPreviews
@Composable
private fun ModShowcaseHeroPreview() {
    FsTheme {
        NebulaBackground {
            ModShowcaseHero(
                state = ModsUiState(
                    loading = false,
                    mods = listOf(
                        ModItem(
                            stringResource(R.string.preview_mod_name),
                            enabled = true,
                            position = 1,
                            xmls = listOf(stringResource(R.string.preview_mod_xml)),
                            author = stringResource(R.string.preview_mod_name_2),
                            sizeBytes = PREVIEW_SIZE,
                        ),
                        ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2),
                    ),
                ),
                onIntent = {},
                playFocus = remember { FocusRequester() },
                modifier = Modifier.padding(FsTheme.spacing.xl),
            )
        }
    }
}

@FsBesideRailPreviews
@Composable
private fun ModShowcaseHeroCompactPreview() {
    FsTheme {
        NebulaBackground {
            ModShowcaseHero(
                state = ModsUiState(
                    loading = false,
                    mods = listOf(
                        ModItem(
                            stringResource(R.string.preview_mod_name),
                            enabled = true,
                            position = 1,
                            xmls = listOf(stringResource(R.string.preview_mod_xml)),
                            author = stringResource(R.string.preview_mod_name_2),
                            sizeBytes = PREVIEW_SIZE,
                        ),
                    ),
                ),
                onIntent = {},
                playFocus = remember { FocusRequester() },
                modifier = Modifier.padding(FsTheme.spacing.xl),
            )
        }
    }
}

@FsPreviews
@Composable
private fun ModShowcaseHeroEmptyPreview() {
    FsTheme {
        NebulaBackground {
            ModShowcaseHero(
                state = ModsUiState(loading = false),
                onIntent = {},
                playFocus = remember { FocusRequester() },
                modifier = Modifier.padding(FsTheme.spacing.xl),
            )
        }
    }
}

private const val PREVIEW_SIZE = 24L * 1024 * 1024
