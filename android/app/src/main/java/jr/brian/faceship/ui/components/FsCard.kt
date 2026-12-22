package jr.brian.faceship.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import jr.brian.faceship.R
import jr.brian.faceship.ui.focus.animateFocusFill
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** A glass panel over the sky that groups rows. Not a focus target itself; its rows are. */
@Composable
fun FsCard(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = FsTheme.shapes.large
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(FsTheme.colors.glass)
            .border(FsTheme.focus.borderWidth, FsTheme.colors.glassBorder, shape)
            .padding(FsTheme.spacing.md),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
        content = content,
    )
}

/**
 * A focusable row inside an [FsCard]: raises and shows the focus ring under D-pad focus, fires
 * [onClick] on A or a tap, and scrolls itself into view. While not [enabled] it stays focusable
 * (so the player can still read why) but does nothing.
 */
@Composable
fun FsFocusRow(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    role: Role = Role.Button,
    enabled: Boolean = true,
    interactionSource: MutableInteractionSource? = null,
    content: @Composable RowScope.() -> Unit,
) {
    val source = interactionSource ?: remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.medium
    val fill by animateFocusFill(
        focused = focused,
        rest = if (selected) colors.glassHigh else Color.Transparent,
        focusedColor = colors.glassHigh,
    )
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.focus.minTarget)
            .fsFocusIndication(source, shape, FsTheme.focus.scaleRow)
            .clip(shape)
            .background(fill)
            .focusControl(onActivate = { if (enabled) onClick() }, interactionSource = source)
            .focusProperties { canFocus = false }
            .clickable(interactionSource = source, indication = ripple(), enabled = enabled, role = role, onClick = onClick)
            .padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.md),
        verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

/** Title over an optional secondary line, for the start of a row. */
@Composable
fun FsRowText(
    title: String,
    modifier: Modifier = Modifier,
    description: String? = null,
) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
        Text(text = title, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
        if (description != null) {
            Text(text = description, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary)
        }
    }
}

/**
 * The switch pattern: the whole row is the focus target and flips on A or a tap; the [Switch]
 * only shows state, so focus never stops on it separately.
 */
@Composable
fun FsSwitchRow(
    title: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    description: String? = null,
) {
    FsFocusRow(
        onClick = { onCheckedChange(!checked) },
        modifier = modifier.semantics { toggleableState = ToggleableState(checked) },
        role = Role.Switch,
    ) {
        FsRowText(title = title, description = description, modifier = Modifier.weight(1f))
        Spacer(Modifier.width(FsTheme.spacing.lg))
        FsSwitch(checked = checked)
    }
}

/**
 * The app's switch look, display only: the row or control around it handles the toggle. Not
 * [enabled]: dimmed, for a row that can't be turned on.
 */
@Composable
fun FsSwitch(checked: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val colors = FsTheme.colors
    Switch(
        checked = checked,
        onCheckedChange = null,
        modifier = modifier,
        enabled = enabled,
        colors = SwitchDefaults.colors(
            checkedTrackColor = colors.accentFill,
            checkedThumbColor = colors.onAccent,
            checkedBorderColor = colors.accentFill,
            uncheckedTrackColor = colors.glassHigh,
            uncheckedThumbColor = colors.textTertiary,
            uncheckedBorderColor = colors.glassBorder,
            disabledUncheckedTrackColor = colors.glass,
            disabledUncheckedThumbColor = colors.glassBorder,
            disabledUncheckedBorderColor = colors.glassBorder,
        ),
    )
}

@FsPreviews
@Composable
private fun FsCardPreview() {
    FsTheme {
        var checked by remember { mutableStateOf(true) }
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        ) {
            FsCard {
                FsSwitchRow(
                    title = stringResource(R.string.preview_row_title),
                    description = stringResource(R.string.preview_row_description),
                    checked = checked,
                    onCheckedChange = { checked = it },
                )
                FsFocusRow(onClick = {}, selected = true) {
                    FsRowText(title = stringResource(R.string.preview_row_selected))
                }
            }
        }
    }
}
