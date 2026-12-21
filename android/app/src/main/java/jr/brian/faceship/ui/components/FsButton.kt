package jr.brian.faceship.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import jr.brian.faceship.R
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

enum class FsButtonStyle { Primary, Secondary }

/** A control's fill: a vertical gradient from [top] to [bottom], with an optional [border]. */
@Immutable
data class FsFill(val top: Color, val bottom: Color = top, val border: Color? = null)

/** The gold gradient for the one main action, a step brighter while focused. */
@Composable
@ReadOnlyComposable
fun goldFill(focused: Boolean): FsFill {
    val colors = FsTheme.colors
    return if (focused) {
        FsFill(top = colors.accentFillFocused, bottom = colors.accentFillHigh)
    } else {
        FsFill(top = colors.accentFillHigh, bottom = colors.accentFill)
    }
}

/** A glass panel fill over the sky, raised while focused. */
@Composable
@ReadOnlyComposable
fun glassFill(focused: Boolean): FsFill {
    val colors = FsTheme.colors
    return FsFill(top = if (focused) colors.glassHigh else colors.glass, border = colors.glassBorder)
}

/** A gamepad and touch button. Primary (gold) is for the one main action on a screen. */
@Composable
fun FsButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    style: FsButtonStyle = FsButtonStyle.Primary,
    interactionSource: MutableInteractionSource? = null,
) {
    val colors = FsTheme.colors
    val spacing = FsTheme.spacing
    val primary = style == FsButtonStyle.Primary
    FsButtonBase(
        onClick = onClick,
        shape = FsTheme.shapes.medium,
        restFill = if (primary) goldFill(focused = false) else glassFill(focused = false),
        focusedFill = if (primary) goldFill(focused = true) else glassFill(focused = true),
        contentColor = if (primary) colors.onAccent else colors.textPrimary,
        scale = FsTheme.focus.scaleControl,
        contentPadding = PaddingValues(horizontal = spacing.xl, vertical = spacing.md),
        modifier = modifier,
        interactionSource = interactionSource,
    ) {
        Text(text = text, style = FsTheme.typography.title, textAlign = TextAlign.Center)
    }
}

/**
 * The focal Play action: the largest, brightest thing on the home screen, in gold. While not
 * [enabled] it goes to plain glass with dim text and focus skips it.
 */
@Composable
fun PlayButton(
    onPlay: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    interactionSource: MutableInteractionSource? = null,
) {
    val colors = FsTheme.colors
    val spacing = FsTheme.spacing
    FsButtonBase(
        onClick = onPlay,
        shape = FsTheme.shapes.pill,
        restFill = if (enabled) goldFill(focused = false) else glassFill(focused = false),
        focusedFill = goldFill(focused = true),
        contentColor = if (enabled) colors.onAccent else colors.textTertiary,
        enabled = enabled,
        scale = FsTheme.focus.scaleControl,
        contentPadding = PaddingValues(horizontal = spacing.xxxl * 2, vertical = spacing.lg),
        modifier = modifier,
        interactionSource = interactionSource,
    ) {
        Text(text = stringResource(R.string.home_play), style = FsTheme.typography.display)
    }
}

/**
 * A square 48dp icon control, such as a move arrow beside a row. While not [enabled] it stays
 * focusable (so focus never drops when it turns off under the cursor) but does nothing and shows
 * its icon dim.
 */
@Composable
fun FsIconButton(
    icon: Painter,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    interactionSource: MutableInteractionSource? = null,
) {
    val colors = FsTheme.colors
    FsButtonBase(
        onClick = onClick,
        shape = FsTheme.shapes.medium,
        restFill = glassFill(focused = false),
        focusedFill = glassFill(focused = true),
        contentColor = if (enabled) colors.textPrimary else colors.textTertiary,
        enabled = enabled,
        focusableWhenDisabled = true,
        scale = FsTheme.focus.scaleControl,
        contentPadding = PaddingValues(FsTheme.spacing.md),
        modifier = modifier,
        interactionSource = interactionSource,
    ) {
        Icon(painter = icon, contentDescription = contentDescription)
    }
}

/** Paints [fill] (animating between fills with the focus motion token) inside [shape]. */
@Composable
fun Modifier.fsFill(fill: FsFill, shape: Shape): Modifier {
    val spec = FsTheme.motion.focus<Color>()
    val top by animateColorAsState(fill.top, spec, label = "fillTop")
    val bottom by animateColorAsState(fill.bottom, spec, label = "fillBottom")
    val border = fill.border
    return clip(shape)
        .background(Brush.verticalGradient(listOf(top, bottom)))
        .then(if (border != null) Modifier.border(FsTheme.focus.borderWidth, border, shape) else Modifier)
}

@Composable
private fun FsButtonBase(
    onClick: () -> Unit,
    shape: Shape,
    restFill: FsFill,
    focusedFill: FsFill,
    contentColor: Color,
    scale: Float,
    contentPadding: PaddingValues,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    focusableWhenDisabled: Boolean = false,
    interactionSource: MutableInteractionSource? = null,
    content: @Composable RowScope.() -> Unit,
) {
    val source = interactionSource ?: remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val minTarget = FsTheme.focus.minTarget
    CompositionLocalProvider(LocalContentColor provides contentColor) {
        Row(
            modifier = modifier
                .defaultMinSize(minWidth = minTarget, minHeight = minTarget)
                .fsFocusIndication(source, shape, scale)
                .fsFill(if (focused) focusedFill else restFill, shape)
                .focusProperties { canFocus = enabled || focusableWhenDisabled }
                .focusControl(onActivate = { if (enabled) onClick() }, interactionSource = source)
                // focusControl owns focus; the clickable is for touch only.
                .focusProperties { canFocus = false }
                .clickable(
                    interactionSource = source,
                    indication = ripple(),
                    enabled = enabled,
                    role = Role.Button,
                    onClick = onClick,
                )
                .padding(contentPadding),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
            content = content,
        )
    }
}

@FsPreviews
@Composable
private fun FsButtonPreview() {
    FsTheme {
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
        ) {
            PlayButton(onPlay = {})
            PlayButton(onPlay = {}, enabled = false)
            FsButton(text = stringResource(R.string.preview_button_primary), onClick = {})
            FsButton(
                text = stringResource(R.string.preview_button_secondary),
                onClick = {},
                style = FsButtonStyle.Secondary,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
                FsIconButton(
                    icon = painterResource(R.drawable.ic_move_up),
                    contentDescription = stringResource(R.string.preview_button_secondary),
                    onClick = {},
                )
                FsIconButton(
                    icon = painterResource(R.drawable.ic_move_down),
                    contentDescription = stringResource(R.string.preview_button_secondary),
                    onClick = {},
                    enabled = false,
                )
            }
        }
    }
}
