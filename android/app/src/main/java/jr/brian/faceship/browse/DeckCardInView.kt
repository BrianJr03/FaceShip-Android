package jr.brian.faceship.browse

import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntSize
import kotlin.reflect.KClass

/** What the deck's Install card shows as an install runs; a change can grow the card. */
internal data class DeckCardPhase(
    val ready: Boolean,
    val installing: Boolean,
    val install: KClass<out InstallStatus>,
)

internal fun ModDetailsUiState.deckCardPhase(rail: Boolean): DeckCardPhase =
    DeckCardPhase(ready = deckShowsOffer(rail), installing = installing, install = install::class)

/**
 * Whether the card scrolls into view on [current]: on every change, but when it first shows only
 * mid install or with its offer, so opening the tab leaves the rail where it is.
 */
internal fun deckCardComesIntoView(previous: DeckCardPhase?, current: DeckCardPhase): Boolean =
    if (previous == null) current.ready || current.installing else previous != current

/**
 * Scrolls the card into view, then its bottom (its buttons), in every scroll around it when
 * [phase] calls for it ([deckCardComesIntoView]). Not tied to focus: the bottom screen never has it.
 */
@Composable
internal fun Modifier.deckCardInView(phase: DeckCardPhase): Modifier {
    val requester = remember { BringIntoViewRequester() }
    val seen = remember { SeenCard() }
    LaunchedEffect(phase) {
        val previous = seen.phase
        seen.phase = phase
        if (!deckCardComesIntoView(previous, phase)) return@LaunchedEffect
        // The new content has laid out by the next frame.
        withFrameNanos { }
        val size = seen.size
        requester.bringIntoView()
        requester.bringIntoView(Rect(0f, size.height.toFloat(), size.width.toFloat(), size.height.toFloat()))
    }
    return bringIntoViewRequester(requester).onSizeChanged { seen.size = it }
}

/** Plain fields, not state: only the effect reads them. */
private class SeenCard {
    var phase: DeckCardPhase? = null
    var size: IntSize = IntSize.Zero
}
