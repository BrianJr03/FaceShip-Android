package jr.brian.faceship.deck

/** Where the control deck is laid out. */
enum class DeckForm {
    /** The Thor's bottom screen: touch only, the gamepad stays on the top screen. */
    Screen,

    /** One screen, docked beside the showcase: narrow, no Import and Play row. */
    Rail,

    /** One screen, under the showcase (a phone held upright, a narrow window). */
    Stacked,
    ;

    /** On the one screen with the showcase: its controls take gamepad focus too. */
    val oneScreen: Boolean
        get() = this != Screen

    /** Import and "Play (n mods)" fixed at the bottom; the rail leaves Play to the showcase beside it. */
    val actionRow: Boolean
        get() = this != Rail
}

/** A loadout name or a Discover search is being typed, so the deck's keyboard is up. */
fun deckKeyboardOpen(tab: DeckTab, naming: Boolean, typing: Boolean): Boolean =
    (tab == DeckTab.Loadout && naming) || (tab == DeckTab.Discover && typing)

/**
 * Whether the deck shows its tab's panel. Stacked on Settings leaves it out: the showcase above
 * has the same settings list, so it is shown once.
 */
fun deckPanelShown(form: DeckForm, tab: DeckTab): Boolean = !(form == DeckForm.Stacked && tab == DeckTab.Settings)
