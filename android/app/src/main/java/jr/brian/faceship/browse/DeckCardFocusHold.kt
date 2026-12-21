package jr.brian.faceship.browse

/**
 * Whether gamepad focus belongs in the rail's Install card. The card's buttons swap as an install
 * runs, and the old one takes focus with it before the new one can be asked; a hold that is moving
 * ignores that loss, so a second swap a frame later (a small file failing right after its
 * download) still knows focus was in the card. Plain fields, not state: only the next composition
 * and the move's effect read them.
 */
internal class DeckCardFocusHold {
    /** Focus is in the card right now. */
    var inCard: Boolean = false
        private set

    private var held = false
    private var moving = false

    fun onFocusChanged(hasFocus: Boolean) {
        inCard = hasFocus
        if (hasFocus) {
            held = true
        } else if (!moving) {
            held = false
        }
    }

    /** Called once as the card composes [focus]: true when focus should move to it. */
    fun follow(focus: DeckCardFocus): Boolean {
        moving = held && focus != DeckCardFocus.Offer
        return moving
    }

    /** The move landed or gave up; from here focus leaving the card means the user left it. */
    fun settle() {
        moving = false
        held = inCard
    }
}
