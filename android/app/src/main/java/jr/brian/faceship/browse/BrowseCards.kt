package jr.brian.faceship.browse

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import coil3.compose.AsyncImage
import jr.brian.faceship.R
import jr.brian.faceship.mods.GbMod
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val THUMBNAIL_RATIO = 16f / 9f
private const val NAME_LINES = 2

/**
 * A GameBanana picture at the size it is shown, on a plain surface while it loads or when it is
 * missing or not from GameBanana's image host.
 */
@Composable
fun GbThumbnail(
    url: String?,
    contentDescription: String?,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .aspectRatio(THUMBNAIL_RATIO)
            .clip(FsTheme.shapes.small)
            .background(FsTheme.colors.surfaceHigh),
    ) {
        val allowed = GbImages.allowed(url)
        if (allowed != null) {
            AsyncImage(
                model = allowed,
                contentDescription = contentDescription,
                contentScale = ContentScale.Crop,
                modifier = Modifier.matchParentSize(),
            )
        }
    }
}

/**
 * One mod in the results: thumbnail, name and author, a badge when [installed], and a Not checked
 * yet tag when [notChecked] (Riivolution only is on). A or a tap opens it.
 */
@Composable
fun GbModCard(
    mod: GbMod,
    onOpen: () -> Unit,
    modifier: Modifier = Modifier,
    installed: Boolean = false,
    notChecked: Boolean = false,
) {
    FsCard(modifier = modifier) {
        FsFocusRow(onClick = onOpen) {
            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
            ) {
                Box {
                    // The name is read out below, so the picture is decorative.
                    GbThumbnail(url = mod.thumbnailUrl, contentDescription = null, modifier = Modifier.fillMaxWidth())
                    if (installed) InstalledBadge(Modifier.align(Alignment.TopStart).padding(FsTheme.spacing.xs))
                    if (notChecked) NotCheckedTag(Modifier.align(Alignment.TopEnd).padding(FsTheme.spacing.xs))
                }
                Text(
                    text = mod.name,
                    style = FsTheme.typography.body,
                    color = FsTheme.colors.textPrimary,
                    minLines = NAME_LINES,
                    maxLines = NAME_LINES,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = FsTheme.spacing.xs),
                )
                Text(
                    text = stringResource(R.string.browse_by, mod.author),
                    style = FsTheme.typography.label,
                    color = FsTheme.colors.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun InstalledBadge(modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Text(
        text = stringResource(R.string.details_installed_short),
        style = FsTheme.typography.label,
        color = colors.onAccent,
        modifier = modifier
            .clip(FsTheme.shapes.pill)
            .background(colors.accent)
            .padding(horizontal = FsTheme.spacing.sm, vertical = FsTheme.spacing.xs),
    )
}

internal fun previewMod(id: Long, name: String, author: String, category: String) = GbMod(
    id = id,
    name = name,
    author = author,
    category = category,
    version = "",
    thumbnailUrl = null,
    likes = 0,
    views = 0,
    updatedEpochSeconds = 0,
)

@FsPreviews
@Composable
private fun GbModCardPreview() {
    FsTheme {
        Box(Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            GbModCard(
                mod = previewMod(
                    id = 1,
                    name = stringResource(R.string.preview_mod_name),
                    author = stringResource(R.string.preview_gb_author),
                    category = stringResource(R.string.preview_gb_category),
                ),
                onOpen = {},
                modifier = Modifier.width(FsTheme.spacing.xxxl * CARD_WIDTH_STEPS),
                installed = true,
            )
        }
    }
}
