package jr.brian.faceship.deck

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.Hyphens
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.Dp
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsFill
import jr.brian.faceship.ui.components.fsFill
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The deck's tabs with the L1 and R1 hints at either end. Touch only: the tabs never take focus,
 * so a tap here leaves the gamepad where it was (L1 and R1 switch them). [compact] for the narrow
 * rail: smaller labels and padding. A label is never cut short: where the labels don't fit on one
 * line beside the hints (a narrow window, a large font), the hints go first, then labels wrap.
 */
@Composable
fun DeckTabs(
    selected: DeckTab,
    onSelect: (DeckTab) -> Unit,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    val labels = DeckTab.entries.map { stringResource(it.labelRes) }
    val previous = stringResource(R.string.deck_hint_previous)
    val next = stringResource(R.string.deck_hint_next)
    val labelStyle = tabLabelStyle(compact)
    val hintStyle = FsTheme.typography.label
    val gap = FsTheme.spacing.sm
    val tabPadding = tabHorizontalPadding(compact)
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    BoxWithConstraints(modifier = modifier) {
        val bounded = constraints.hasBoundedWidth
        val width = constraints.maxWidth
        val showHints = remember(bounded, width, labels, previous, next, labelStyle, hintStyle, gap, tabPadding, density) {
            fun measure(text: String, style: TextStyle) = measurer.measure(text, style, softWrap = false, maxLines = 1).size.width
            !bounded || shoulderHintsFit(
                available = width,
                widestLabel = labels.maxOf { measure(it, labelStyle) },
                tabPadding = with(density) { tabPadding.roundToPx() },
                hints = measure(previous, hintStyle) + measure(next, hintStyle),
                gap = with(density) { gap.roundToPx() },
                tabs = labels.size,
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth().selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(gap),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (showHints) {
                ShoulderHint(text = previous, description = stringResource(R.string.deck_hint_previous_description))
            }
            DeckTab.entries.forEachIndexed { index, tab ->
                DeckTabButton(
                    text = labels[index],
                    selected = tab == selected,
                    onClick = { onSelect(tab) },
                    compact = compact,
                    modifier = Modifier.weight(1f),
                )
            }
            if (showHints) {
                ShoulderHint(text = next, description = stringResource(R.string.deck_hint_next_description))
            }
        }
    }
}

/**
 * Whether [tabs] equal tabs as wide as the [widestLabel] plus [tabPadding] each side, and the two
 * shoulder [hints], fit on one line of [available] width with [gap] between each (all in pixels).
 */
internal fun shoulderHintsFit(available: Int, widestLabel: Int, tabPadding: Int, hints: Int, gap: Int, tabs: Int): Boolean {
    val tabsWidth = tabs * (widestLabel + 2 * tabPadding)
    return tabsWidth + hints + (tabs + 1) * gap <= available
}

@Composable
private fun tabLabelStyle(compact: Boolean): TextStyle =
    (if (compact) FsTheme.typography.label else FsTheme.typography.title).copy(hyphens = Hyphens.Auto)

@Composable
private fun tabHorizontalPadding(compact: Boolean): Dp = if (compact) FsTheme.spacing.xs else FsTheme.spacing.md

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
            .padding(horizontal = tabHorizontalPadding(compact), vertical = FsTheme.spacing.sm),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = tabLabelStyle(compact),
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

/** A phone held upright (360 dp), at the regular and a 2.0x font: the hints step aside first. */
@Preview(name = "Light, narrow", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 360, showBackground = true)
@Preview(name = "Dark, narrow", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 360, showBackground = true)
@Preview(name = "Light, narrow, 2.0x font", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 360, fontScale = 2f, showBackground = true)
@Preview(name = "Dark, narrow, 2.0x font", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 360, fontScale = 2f, showBackground = true)
@Composable
private fun DeckTabsNarrowPreview() {
    FsTheme {
        DeckTabs(
            selected = DeckTab.Loadout,
            onSelect = {},
            modifier = Modifier
                .fillMaxWidth()
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.lg),
        )
    }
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
