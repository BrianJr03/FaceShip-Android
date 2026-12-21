package jr.brian.faceship.deck

import androidx.compose.foundation.focusGroup
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import jr.brian.faceship.ui.focus.isBackKey

/** The showcase asks for its first focus a frame after it is composed; a restore goes after that. */
private const val RESTORE_SETTLE_FRAMES = 2

/**
 * One requester per [DeckPane], and the move [focus] asks for ([RailFocusState.moveTo]) made with
 * them, shared by the single screen's layouts.
 */
@Composable
internal fun rememberPaneRequesters(
    focus: RailFocusState,
    onFocusIntent: (RailFocusIntent) -> Unit,
): Map<DeckPane, FocusRequester> {
    val requesters = remember { DeckPane.entries.associateWith { FocusRequester() } }
    val currentOnFocusIntent by rememberUpdatedState(onFocusIntent)
    LaunchedEffect(focus.moveTo) {
        val target = focus.moveTo ?: return@LaunchedEffect
        if (focus.restoring) repeat(RESTORE_SETTLE_FRAMES) { withFrameNanos { } }
        runCatching { requesters.getValue(target).requestFocus(FocusDirection.Enter) }
        currentOnFocusIntent(RailFocusIntent.Moved)
    }
    return requesters
}

/** One half of the single screen: focus comes back to where it last was in it. */
internal fun Modifier.pane(
    pane: DeckPane,
    requester: FocusRequester,
    onFocusIntent: (RailFocusIntent) -> Unit,
): Modifier = focusRequester(requester)
    .onFocusChanged { if (it.hasFocus) onFocusIntent(RailFocusIntent.Entered(pane)) }
    .focusRestorer()
    .focusGroup()

/** B in the deck half goes back to the showcase (a keyboard inside takes it first). */
internal fun Modifier.deckBack(onFocusIntent: (RailFocusIntent) -> Unit): Modifier = onKeyEvent { event ->
    if (!event.isBackKey()) return@onKeyEvent false
    if (event.type == KeyEventType.KeyDown && event.nativeKeyEvent.repeatCount == 0) {
        onFocusIntent(RailFocusIntent.Back)
    }
    true
}
