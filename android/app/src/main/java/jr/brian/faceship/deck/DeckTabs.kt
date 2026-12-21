package jr.brian.faceship.deck

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsFill
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The deck's tabs with the L1 and R1 hints at either end. Touch only: the tabs never take focus,
 * so a tap here leaves the gamepad where it was (L1 and R1 switch them). [compact] for the narrow
 * rail: smaller labels and padding.
 */
@Composable
fun DeckTabs(
    selected: DeckTab,
    onSelect: (DeckTab) -> Unit,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    Row(
        modifier = modifier.selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ShoulderHint(
            text = stringResource(R.string.deck_hint_previous),
            description = stringResource(R.string.deck_hint_previous_description),
        )
        DeckTab.entries.forEach { tab ->
            DeckTabButton(
                text = stringResource(tab.labelRes),
                selected = tab == selected,
                onClick = { onSelect(tab) },
                compact = compact,
                modifier = Modifier.weight(1f),
            )
        }
        ShoulderHint(
            text = stringResource(R.string.deck_hint_next),
            description = stringResource(R.string.deck_hint_next_description),
        )
    }
}

@Composable
private fun DeckTabButton(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    val colors = FsTheme.colors
    val fill = if (selected) {
        FsFill(top = colors.glassHigh, border = colors.accent)
    } else {
        FsFill(top = Color.Transparent, border = colors.glassBorder)
    }
    Box(
        modifier = modifier
            .heightIn(min = FsTheme.focus.minTarget)
            .fsFill(fill, FsTheme.shapes.pill)
            .focusProperties { canFocus = false }
            .selectable(
                selected = selected,
                interactionSource = null,
                indication = ripple(),
                role = Role.Tab,
                onClick = onClick,
            )
            .padding(horizontal = if (compact) FsTheme.spacing.xs else FsTheme.spacing.md, vertical = FsTheme.spacing.sm),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = if (compact) FsTheme.typography.label else FsTheme.typography.title,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            color = if (selected) colors.accent else colors.textSecondary,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun ShoulderHint(text: String, description: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = modifier.semantics { contentDescription = description },
    )
}

@FsPreviews
@Composable
private fun DeckTabsPreview() {
    FsTheme {
        DeckTabs(
            selected = DeckTab.Discover,
            onSelect = {},
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
        )
    }
}
