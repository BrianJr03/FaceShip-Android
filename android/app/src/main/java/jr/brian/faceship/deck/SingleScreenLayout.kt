package jr.brian.faceship.deck

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp

private const val KEY_SHOWCASE = "showcase"
private const val KEY_DECK = "deck"

/** How the showcase and the deck share one screen. */
enum class SingleScreenMode {
    /** Side by side, the deck as a rail (the Thor's top screen, a phone or tablet held sideways). */
    Rail,

    /** The showcase on top and the deck under it (a phone held upright, a narrow window). */
    Stacked,
}

/**
 * The layout for a window of [width] by [height]: the rail wherever it keeps its minimum width
 * beside a showcase as wide, else stacked. Window size, not orientation: a wide portrait tablet
 * keeps the rail and a narrow landscape split screen stacks. A window short as well as narrow
 * (a small split screen) stacks too, each half scrolling, until it gets a paged layout of its own.
 */
@Suppress("UNUSED_PARAMETER")
fun singleScreenMode(width: Dp, height: Dp): SingleScreenMode =
    if (width >= RailMinWidth * 2) SingleScreenMode.Rail else SingleScreenMode.Stacked

/**
 * One screen: the [showcase] and the [deck] laid out by the window's size ([singleScreenMode]),
 * as a [RailLayout] or a [StackedLayout]. Each half keeps its saved state (scroll positions) when
 * the activity comes back in the other layout after a rotation or a resize. [tab] and
 * [keyboardOpen] decide what the stacked layout shows.
 */
@Composable
fun SingleScreenLayout(
    focus: RailFocusState,
    onFocusIntent: (RailFocusIntent) -> Unit,
    tab: DeckTab,
    keyboardOpen: Boolean,
    showcase: @Composable () -> Unit,
    deck: @Composable (DeckForm) -> Unit,
    modifier: Modifier = Modifier,
) {
    val saved = rememberSaveableStateHolder()
    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val savedShowcase = @Composable { saved.SaveableStateProvider(KEY_SHOWCASE, showcase) }
        when (singleScreenMode(maxWidth, maxHeight)) {
            SingleScreenMode.Rail -> RailLayout(
                focus = focus,
                onFocusIntent = onFocusIntent,
                showcase = savedShowcase,
                rail = { saved.SaveableStateProvider(KEY_DECK) { deck(DeckForm.Rail) } },
            )
            SingleScreenMode.Stacked -> StackedLayout(
                focus = focus,
                onFocusIntent = onFocusIntent,
                showcase = savedShowcase,
                deck = { saved.SaveableStateProvider(KEY_DECK) { deck(DeckForm.Stacked) } },
                showcaseShown = !keyboardOpen,
                panelShown = deckPanelShown(DeckForm.Stacked, tab),
            )
        }
    }
}
