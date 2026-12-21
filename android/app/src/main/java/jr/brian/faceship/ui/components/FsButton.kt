package jr.brian.faceship.ui.components

import androidx.compose.foundation.background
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
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import jr.brian.faceship.R
import jr.brian.faceship.ui.focus.animateFocusFill
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

enum class FsButtonStyle { Primary, Secondary }

/** A gamepad and touch button. Primary is for the one main action on a screen. */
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
        restFill = if (primary) colors.accent else colors.surfaceHigh,
        focusedFill = if (primary) colors.accentFocused else colors.surfaceHigh,
        contentColor = if (primary) colors.onAccent else colors.textPrimary,
        scale = FsTheme.focus.scaleControl,
        contentPadding = PaddingValues(horizontal = spacing.xl, vertical = spacing.md),
        modifier = modifier,
        interactionSource = interactionSource,
    ) {
        Text(text = text, style = FsTheme.typography.title, textAlign = TextAlign.Center)
    }
}

/** The focal Play action: the largest, brightest thing on the home screen. */
@Composable
fun PlayButton(
    onPlay: () -> Unit,
    modifier: Modifier = Modifier,
    interactionSource: MutableInteractionSource? = null,
) {
    val colors = FsTheme.colors
    val spacing = FsTheme.spacing
    FsButtonBase(
        onClick = onPlay,
        shape = FsTheme.shapes.pill,
        restFill = colors.accent,
        focusedFill = colors.accentFocused,
        contentColor = colors.onAccent,
        scale = FsTheme.focus.scaleControl,
        contentPadding = PaddingValues(horizontal = spacing.xxxl * 2, vertical = spacing.lg),
        modifier = modifier,
        interactionSource = interactionSource,
    ) {
        Text(text = stringResource(R.string.home_play), style = FsTheme.typography.display)
    }
}

@Composable
private fun FsButtonBase(
    onClick: () -> Unit,
    shape: Shape,
    restFill: Color,
    focusedFill: Color,
    contentColor: Color,
    scale: Float,
    contentPadding: PaddingValues,
    modifier: Modifier = Modifier,
    interactionSource: MutableInteractionSource? = null,
    content: @Composable RowScope.() -> Unit,
) {
    val source = interactionSource ?: remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val fill by animateFocusFill(focused, restFill, focusedFill)
    val minTarget = FsTheme.focus.minTarget
    CompositionLocalProvider(LocalContentColor provides contentColor) {
        Row(
            modifier = modifier
                .defaultMinSize(minWidth = minTarget, minHeight = minTarget)
                .fsFocusIndication(source, shape, scale)
                .clip(shape)
                .background(fill)
                .focusControl(onActivate = onClick, interactionSource = source)
                // focusControl owns focus; the clickable is for touch only.
                .focusProperties { canFocus = false }
                .clickable(interactionSource = source, indication = ripple(), role = Role.Button, onClick = onClick)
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
            FsButton(text = stringResource(R.string.preview_button_primary), onClick = {})
            FsButton(
                text = stringResource(R.string.preview_button_secondary),
                onClick = {},
                style = FsButtonStyle.Secondary,
            )
        }
    }
}
