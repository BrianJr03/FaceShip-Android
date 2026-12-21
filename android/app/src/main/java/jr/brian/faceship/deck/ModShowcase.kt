package jr.brian.faceship.deck

import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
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
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val ART_RATIO = 16f / 9f
private const val NAME_LINES = 2
private const val FILES_LINES = 2

/**
 * The focused mod on the bottom deck: its cover beside its load order (or Off), name, author and
 * size when known, and its Riivolution files. Focusing a mod on the top screen changes it; the
 * top screen's card stays the game.
 */
@Composable
fun ModDetails(mod: ModItem, onCount: Int, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        verticalAlignment = Alignment.Top,
    ) {
        ModArt(
            name = mod.name,
            thumbnailUrl = mod.thumbnailUrl,
            small = true,
            ratio = 1f,
            modifier = Modifier.size(FsTheme.sky.planetSmall),
        )
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
            LoadOrderLabel(mod = mod, onCount = onCount)
            Text(
                text = mod.name,
                style = FsTheme.typography.title,
                color = FsTheme.colors.textPrimary,
                maxLines = NAME_LINES,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.semantics { heading() },
            )
            metaLine(mod)?.let { meta ->
                Text(text = meta, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary)
            }
            ModFilesLine(mod = mod)
        }
    }
}

/**
 * The focused mod in a line or two under the single screen's filmstrip, which has no deck below:
 * its name and load order, then its Riivolution files.
 */
@Composable
fun ModDetailsLine(mod: ModItem, onCount: Int, modifier: Modifier = Modifier) {
    Column(modifier = modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = mod.name,
                style = FsTheme.typography.title,
                color = FsTheme.colors.textPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            LoadOrderLabel(mod = mod, onCount = onCount)
        }
        ModFilesLine(mod = mod)
    }
}

/** "Load order 2 of 3" in the success color while on, else Off. */
@Composable
private fun LoadOrderLabel(mod: ModItem, onCount: Int, modifier: Modifier = Modifier) {
    Text(
        text = mod.position?.let { stringResource(R.string.loadout_load_order, it, onCount) }
            ?: stringResource(R.string.loadout_off),
        style = FsTheme.typography.label,
        color = if (mod.enabled) FsTheme.colors.success else FsTheme.colors.textSecondary,
        modifier = modifier,
    )
}

/** The mod's Riivolution files in one wrapped line, or a note that it has none. */
@Composable
private fun ModFilesLine(mod: ModItem, modifier: Modifier = Modifier) {
    val text = if (mod.xmls.isEmpty()) {
        stringResource(R.string.bottom_mod_no_xmls)
    } else {
        stringResource(R.string.loadout_files_line, mod.xmls.joinToString(stringResource(R.string.loadout_list_separator)))
    }
    Text(
        text = text,
        style = FsTheme.typography.body,
        color = if (mod.xmls.isEmpty()) FsTheme.colors.textTertiary else FsTheme.colors.textSecondary,
        maxLines = FILES_LINES,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

/**
 * A mod's picture: its cover at [thumbnailUrl], over a planet-colored gradient tile with the first
 * letter of its [name] that shows while it loads, when it fails, or when there is none.
 * Decorative: the name is always shown next to it. The cover is cropped to [ratio] (width / height).
 */
@Composable
fun ModArt(
    name: String,
    thumbnailUrl: String?,
    modifier: Modifier = Modifier,
    small: Boolean = false,
    ratio: Float = ART_RATIO,
) {
    val colors = FsTheme.colors
    Box(
        modifier = modifier
            .aspectRatio(ratio)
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

@Composable
private fun previewMod(enabled: Boolean = true): ModItem = ModItem(
    stringResource(R.string.preview_mod_name),
    enabled = enabled,
    position = if (enabled) 1 else null,
    xmls = listOf(stringResource(R.string.preview_mod_xml)),
    author = stringResource(R.string.preview_mod_name_2),
    sizeBytes = PREVIEW_SIZE,
)

@FsPreviews
@Composable
private fun ModDetailsPreview() {
    FsTheme {
        NebulaBackground {
            FsCard(modifier = Modifier.padding(FsTheme.spacing.xl)) {
                ModDetails(mod = previewMod(), onCount = 2)
            }
        }
    }
}

@FsPreviews
@Composable
private fun ModDetailsOffPreview() {
    FsTheme {
        NebulaBackground {
            FsCard(modifier = Modifier.padding(FsTheme.spacing.xl)) {
                ModDetails(mod = previewMod(enabled = false).copy(xmls = emptyList()), onCount = 2)
            }
        }
    }
}

@FsPreviews
@Composable
private fun ModDetailsLinePreview() {
    FsTheme {
        NebulaBackground {
            ModDetailsLine(mod = previewMod(), onCount = 2, modifier = Modifier.padding(FsTheme.spacing.xl))
        }
    }
}

private const val PREVIEW_SIZE = 24L * 1024 * 1024
