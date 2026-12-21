package jr.brian.faceship.settings

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import coil3.compose.AsyncImagePainter
import coil3.compose.rememberAsyncImagePainter
import jr.brian.faceship.R
import jr.brian.faceship.appicon.StarshipIcon
import jr.brian.faceship.themeart.ArtLoad
import jr.brian.faceship.ui.components.rememberThemeArtRequest
import jr.brian.faceship.ui.focus.animateFocusFill
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * One app icon to choose: its preview over a title and caption, on glass. Chosen shows an accent
 * outline and a check badge. While not [available] it is dimmed but stays focusable, so the
 * player can still read why and press it to go set things up.
 */
@Composable
internal fun AppIconTile(
    title: String,
    caption: String,
    selected: Boolean,
    available: Boolean,
    role: Role,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    stateLabel: String? = null,
    preview: @Composable () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val colors = FsTheme.colors
    val focus = FsTheme.focus
    val shape = FsTheme.shapes.medium
    val fill by animateFocusFill(focused = focused, rest = colors.glass, focusedColor = colors.glassHigh)
    val outline by animateColorAsState(
        targetValue = if (selected) colors.accent else colors.glassBorder,
        animationSpec = FsTheme.motion.state(),
        label = "appIconOutline",
    )
    Box(
        modifier = modifier
            .heightIn(min = focus.minTarget)
            .fsFocusIndication(source, shape, if (FsTheme.motion.reduced) 1f else focus.scaleTile)
            .clip(shape)
            .background(fill)
            .border(if (selected) focus.selectedWidth else focus.borderWidth, outline, shape)
            .semantics {
                if (role == Role.RadioButton) this.selected = selected
                if (stateLabel != null) stateDescription = stateLabel
            }
            .focusControl(onActivate = onClick, interactionSource = source)
            .focusProperties { canFocus = false }
            .clickable(interactionSource = source, indication = ripple(), role = role, onClick = onClick),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(FsTheme.spacing.md),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        ) {
            preview()
            Text(
                text = title,
                style = FsTheme.typography.body,
                color = if (available) colors.textPrimary else colors.textTertiary,
                textAlign = TextAlign.Center,
            )
            Text(
                text = caption,
                style = FsTheme.typography.label,
                color = if (available) colors.textSecondary else colors.textTertiary,
                textAlign = TextAlign.Center,
            )
        }
        if (selected) {
            CheckBadge(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(FsTheme.spacing.sm),
            )
        }
    }
}

@Composable
private fun CheckBadge(modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    Box(
        modifier = modifier
            .size(FsTheme.sky.appIconBadge)
            .clip(CircleShape)
            .background(colors.accentFill),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_check),
            contentDescription = null,
            tint = colors.onAccent,
            modifier = Modifier.padding(FsTheme.spacing.xs),
        )
    }
}

/**
 * An adaptive icon as a round launcher shows it: the middle of the 108 dp canvas, in a circle the
 * size of the app icon preview. The planet icon's sky is the ground.
 */
@Composable
private fun IconCanvas(modifier: Modifier = Modifier, content: @Composable BoxScope.() -> Unit) {
    val side = FsTheme.sky.appIconPreview
    Box(
        modifier = modifier
            .size(side)
            .clip(CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painter = painterResource(R.drawable.ic_launcher_planet_background),
            contentDescription = null,
            contentScale = ContentScale.FillBounds,
            modifier = Modifier.requiredSize(side * (StarshipIcon.CANVAS_DP / StarshipIcon.VISIBLE_DP)),
        )
        content()
    }
}

/** The bundled planet icon. Decorative: the tile's title names it. */
@Composable
internal fun PlanetIconPreview(modifier: Modifier = Modifier) {
    val side = FsTheme.sky.appIconPreview
    IconCanvas(modifier = modifier) {
        Image(
            painter = painterResource(R.drawable.ic_launcher_planet_foreground),
            contentDescription = null,
            contentScale = ContentScale.FillBounds,
            modifier = Modifier.requiredSize(side * (StarshipIcon.CANVAS_DP / StarshipIcon.VISIBLE_DP)),
        )
    }
}

/**
 * The Starship icon as the shortcut will look: the ship from [path] over the planet's sky, the
 * same proportions [StarshipIcon] draws. With no picture (or one that won't load) an outline
 * stands in, dimmed while not [available].
 */
@Composable
internal fun StarshipIconPreview(path: String?, available: Boolean, modifier: Modifier = Modifier) {
    if (path == null) {
        ShipSilhouette(available = available, modifier = modifier)
        return
    }
    val ship = FsTheme.sky.appIconPreview * (StarshipIcon.SHIP_DP / StarshipIcon.VISIBLE_DP)
    val painter = rememberAsyncImagePainter(rememberThemeArtRequest(path, ship, ship))
    val state by painter.state.collectAsState()
    val load = ArtLoad.of(
        path = path,
        loaded = state is AsyncImagePainter.State.Success,
        failed = state is AsyncImagePainter.State.Error,
    )
    if (load == ArtLoad.Fallback) {
        ShipSilhouette(available = available, modifier = modifier)
        return
    }
    IconCanvas(modifier = modifier) {
        if (load == ArtLoad.Shown) {
            Image(painter = painter, contentDescription = null, modifier = Modifier.size(ship))
        }
    }
}

@Composable
private fun ShipSilhouette(available: Boolean, modifier: Modifier = Modifier) {
    val colors = FsTheme.colors
    val side = FsTheme.sky.appIconPreview
    Box(
        modifier = modifier
            .size(side)
            .alpha(if (available) 1f else FsTheme.sky.swatchDisabledAlpha)
            .border(FsTheme.focus.selectedWidth, colors.textTertiary, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_swatch_star),
            contentDescription = null,
            tint = colors.textTertiary,
            modifier = Modifier.size(side / SILHOUETTE_GLYPH_SHARE),
        )
    }
}

private const val SILHOUETTE_GLYPH_SHARE = 3

@FsPreviews
@Composable
private fun AppIconTilesPreview() {
    FsTheme {
        Row(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            AppIconTile(
                title = stringResource(R.string.settings_app_icon_planet),
                caption = stringResource(R.string.settings_app_icon_planet_caption),
                selected = true,
                available = true,
                role = Role.RadioButton,
                onClick = {},
                modifier = Modifier.width(FsTheme.sky.appIconTile),
            ) { PlanetIconPreview() }
            AppIconTile(
                title = stringResource(R.string.settings_app_icon_starship),
                caption = stringResource(R.string.settings_app_icon_needs_game_files),
                selected = false,
                available = false,
                role = Role.Button,
                onClick = {},
                modifier = Modifier.width(FsTheme.sky.appIconTile),
            ) { StarshipIconPreview(path = null, available = false) }
        }
    }
}
