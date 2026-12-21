package jr.brian.faceship.deck

/** The two halves of the single screen: the showcase and the deck docked beside it as a rail. */
enum class DeckPane {
    Showcase,
    Rail,
    ;

    val other: DeckPane
        get() = if (this == Showcase) Rail else Showcase
}

/**
 * Where gamepad focus is on the single screen ([pane], from what actually holds focus) and where
 * it was asked to go ([moveTo], until the move is made).
 */
data class RailFocusState(val pane: DeckPane = DeckPane.Showcase, val moveTo: DeckPane? = null)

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
    RailFocusIntent.Switch -> copy(moveTo = pane.other)
    RailFocusIntent.Back -> if (pane == DeckPane.Rail) copy(moveTo = DeckPane.Showcase) else this
    is RailFocusIntent.Entered -> copy(pane = intent.pane, moveTo = moveTo.takeIf { it != intent.pane })
    RailFocusIntent.Moved -> copy(moveTo = null)
}
