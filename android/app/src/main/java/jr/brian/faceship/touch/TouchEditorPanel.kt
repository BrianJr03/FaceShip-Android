package jr.brian.faceship.touch

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The layout editor's panel, centered at the top of [safe] (at the bottom while [atBottom], so it
 * never sits on the picked part): what is picked, or this window shape's layout and how to edit
 * it; Smaller, Larger and Hide or Show for the picked part ([selectedHidden] is null with none);
 * Reset to default and Done, the focal action. [onPlaced] gets where it is, in dp.
 */
@Composable
fun TouchEditorPanel(
    title: String,
    selectedHidden: Boolean?,
    overlapping: Boolean,
    onSmaller: () -> Unit,
    onLarger: () -> Unit,
    onToggleHidden: () -> Unit,
    onReset: () -> Unit,
    onDone: () -> Unit,
    atBottom: Boolean,
    safe: TouchRect,
    onPlaced: (TouchRect) -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val shape = FsTheme.shapes.large
    val spacing = FsTheme.spacing
    Box(
        modifier = modifier
            .absoluteOffset(x = safe.left.dp, y = safe.top.dp)
            .size(safe.width.dp, safe.height.dp),
    ) {
        Column(
            modifier = Modifier
                .align(if (atBottom) Alignment.BottomCenter else Alignment.TopCenter)
                .widthIn(max = FsTheme.touchControls.editorPanelMaxWidth)
                .onGloballyPositioned { coordinates ->
                    val position = coordinates.positionInRoot()
                    with(density) {
                        onPlaced(
                            TouchRect(
                                position.x.toDp().value,
                                position.y.toDp().value,
                                (position.x + coordinates.size.width).toDp().value,
                                (position.y + coordinates.size.height).toDp().value,
                            ),
                        )
                    }
                }
                .clip(shape)
                .background(FsTheme.colors.glassHigh)
                .border(FsTheme.focus.borderWidth, FsTheme.colors.glassBorder, shape)
                .padding(spacing.lg),
            verticalArrangement = Arrangement.spacedBy(spacing.sm),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = title,
                style = FsTheme.typography.title,
                color = FsTheme.colors.textPrimary,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text = stringResource(if (overlapping) R.string.touch_editor_overlap else R.string.touch_editor_hint),
                style = FsTheme.typography.label,
                color = if (overlapping) FsTheme.colors.warning else FsTheme.colors.textSecondary,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(spacing.sm, Alignment.CenterHorizontally),
                verticalArrangement = Arrangement.spacedBy(spacing.sm),
            ) {
                if (selectedHidden != null) {
                    FsButton(text = stringResource(R.string.touch_editor_smaller), onClick = onSmaller, style = FsButtonStyle.Secondary)
                    FsButton(text = stringResource(R.string.touch_editor_larger), onClick = onLarger, style = FsButtonStyle.Secondary)
                    FsButton(
                        text = stringResource(if (selectedHidden) R.string.touch_editor_show else R.string.touch_editor_hide),
                        onClick = onToggleHidden,
                        style = FsButtonStyle.Secondary,
                    )
                }
                FsButton(text = stringResource(R.string.touch_editor_reset), onClick = onReset, style = FsButtonStyle.Secondary)
                FsButton(text = stringResource(R.string.touch_editor_done), onClick = onDone)
            }
        }
    }
}

@FsPreviews
@Composable
private fun TouchEditorPanelPreview() {
    FsTheme {
        Box(Modifier.background(FsTheme.colors.background)) {
            TouchEditorPanel(
                title = stringResource(R.string.touch_button_rt),
                selectedHidden = false,
                overlapping = true,
                onSmaller = {},
                onLarger = {},
                onToggleHidden = {},
                onReset = {},
                onDone = {},
                atBottom = false,
                safe = TouchRect(16f, 16f, 816f, 452f),
                onPlaced = {},
            )
        }
    }
}
