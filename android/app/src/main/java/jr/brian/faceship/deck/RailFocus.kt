package jr.brian.faceship.deck

/** The two halves of the single screen: the showcase and the deck (beside it as a rail, or under it). */
enum class DeckPane {
    Showcase,
    Rail,
    ;

    val other: DeckPane
        get() = if (this == Showcase) Rail else Showcase
}

/**
 * Where gamepad focus is on the single screen ([pane], from what actually holds focus) and where
 * it was asked to go ([moveTo], until the move is made). [restoring] while the move puts focus back
 * where it was before the activity was recreated (a rotation, a resize): it waits for the
 * showcase's own first focus, so it lands last.
 */
data class RailFocusState(
    val pane: DeckPane = DeckPane.Showcase,
    val moveTo: DeckPane? = null,
    val restoring: Boolean = false,
)

/**
 * Focus as the activity starts again with [saved] (the pane focus was in, or null): back to the
 * deck if it was there; the showcase takes its own first focus anyway.
 */
fun restoredRailFocus(saved: DeckPane?): RailFocusState =
    if (saved == DeckPane.Rail) RailFocusState(moveTo = DeckPane.Rail, restoring = true) else RailFocusState()

sealed interface RailFocusIntent {
    /** Select: to the other pane. */
    data object Switch : RailFocusIntent

    /** B in the rail: back to the showcase. */
    data object Back : RailFocusIntent

    /** Focus landed in [pane], by a move or on its own (a tab's first focus, a tap). */
    data class Entered(val pane: DeckPane) : RailFocusIntent

    /** The asked-for move was tried, so it isn't tried again. */
    data object Moved : RailFocusIntent
}

fun RailFocusState.reduce(intent: RailFocusIntent): RailFocusState = when (intent) {
    RailFocusIntent.Switch -> copy(moveTo = pane.other, restoring = false)
    RailFocusIntent.Back -> if (pane == DeckPane.Rail) copy(moveTo = DeckPane.Showcase, restoring = false) else this
    is RailFocusIntent.Entered -> {
        val pending = moveTo.takeIf { it != intent.pane }
        copy(pane = intent.pane, moveTo = pending, restoring = restoring && pending != null)
    }
    RailFocusIntent.Moved -> copy(moveTo = null, restoring = false)
}
