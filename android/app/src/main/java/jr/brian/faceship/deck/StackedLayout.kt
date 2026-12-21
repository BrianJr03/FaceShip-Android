package jr.brian.faceship.deck

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.system.LocalSafeDrawingSides
import jr.brian.faceship.ui.theme.FsTheme

/** The deck gets a little more than half, so a short window still shows its tabs, two rows and its buttons. */
private const val DECK_SHARE = 0.55f

/** True in the showcase over a stacked deck, so its hints send the player down instead of to the side. */
val LocalDeckBelow = staticCompositionLocalOf { false }

private val AllSides = WindowInsetsSides.Horizontal + WindowInsetsSides.Vertical
private val TopHalfSides = WindowInsetsSides.Top + WindowInsetsSides.Horizontal
private val BottomHalfSides = WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal

/**
 * One narrow screen (a phone held upright, a narrow window): the [showcase] on top and the [deck]
 * under it, like the Thor's two screens in one window, so the deck's tabs and its Import and Play
 * row sit in the thumb zone. Each half scrolls inside its own space and pads only for the window
 * edges it has. The deck's controls take gamepad focus; Select ([RailFocusIntent.Switch]) moves
 * focus between the halves, returning to where it last was in each, and B in the deck goes back to
 * the showcase. Without [showcaseShown] (a keyboard is up in the deck) the deck takes the whole
 * height; without [panelShown] (Settings, whose list is in the showcase) the deck keeps only its
 * tabs and buttons and the showcase takes the rest.
 */
@Composable
fun StackedLayout(
    focus: RailFocusState,
    onFocusIntent: (RailFocusIntent) -> Unit,
    showcase: @Composable () -> Unit,
    deck: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    showcaseShown: Boolean = true,
    panelShown: Boolean = true,
) {
    val requesters = rememberPaneRequesters(focus, onFocusIntent)
    val shares = stackedShares(showcaseShown = showcaseShown, panelShown = panelShown)
    Column(modifier = modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .then(shares.showcase?.let { Modifier.weight(it) } ?: Modifier.collapsed())
                .pane(DeckPane.Showcase, requesters.getValue(DeckPane.Showcase), onFocusIntent),
        ) {
            CompositionLocalProvider(
                LocalSafeDrawingSides provides TopHalfSides,
                LocalDeckBelow provides true,
                content = showcase,
            )
        }
        if (showcaseShown) {
            StackedDivider()
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .then(shares.deck?.let { Modifier.weight(it) } ?: Modifier)
                .deckBack(onFocusIntent)
                .pane(DeckPane.Rail, requesters.getValue(DeckPane.Rail), onFocusIntent),
        ) {
            CompositionLocalProvider(
                LocalDeckGamepad provides true,
                LocalSafeDrawingSides provides if (showcaseShown) BottomHalfSides else AllSides,
                content = deck,
            )
        }
    }
}

/**
 * The shares of the height the [showcase] and the [deck] take; null for the showcase while it is
 * hidden, and for the deck when it is only as tall as its tabs and buttons.
 */
internal data class StackedShares(val showcase: Float?, val deck: Float?)

internal fun stackedShares(showcaseShown: Boolean, panelShown: Boolean): StackedShares = when {
    !showcaseShown -> StackedShares(showcase = null, deck = 1f)
    panelShown -> StackedShares(showcase = 1f - DECK_SHARE, deck = DECK_SHARE)
    else -> StackedShares(showcase = 1f, deck = null)
}

/**
 * Hidden but still composed (its scroll and first focus kept): neither measured nor placed, so it
 * takes no room and the gamepad can't reach it.
 */
private fun Modifier.collapsed(): Modifier = layout { _, constraints -> layout(constraints.maxWidth, 0) {} }

@Composable
private fun StackedDivider(modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(FsTheme.focus.borderWidth)
            .background(FsTheme.colors.glassBorder),
    )
}
