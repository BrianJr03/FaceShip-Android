package jr.brian.faceship.deck

import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsUiState

/** What the Loadout shows under the game card. */
enum class ModsSection {
    /** Still loading, or no mods and no card (checklist or crash) whose Mods button it could point to. */
    Hidden,

    /** The Mods label and a line that leads to the card's Mods button. */
    Empty,

    /** The Mods label, the filmstrip and the button hints. */
    Row,
}

/** The section under the card; [cardShown] is false while the checklist or crash card takes its place. */
fun modsSection(state: ModsUiState, cardShown: Boolean): ModsSection = when {
    state.loading -> ModsSection.Hidden
    state.mods.isNotEmpty() -> ModsSection.Row
    cardShown -> ModsSection.Empty
    else -> ModsSection.Hidden
}

/**
 * The focused mod shown in a line under the filmstrip: only on the single screen ([deckShowing]
 * false, where no bottom deck shows it), and not while it is carried (the hint line says how to
 * place it then).
 */
fun belowRowDetails(state: ModsUiState, deckShowing: Boolean): ModItem? =
    if (deckShowing || state.carrying != null) null else state.showcased

/**
 * The focused mod's details at the top of the bottom deck's Loadout: not in the single screen's
 * [rail] (the line under the filmstrip has them), nor while a loadout name is typed.
 */
fun deckDetails(state: ModsUiState, rail: Boolean, naming: Boolean): ModItem? =
    if (rail || naming || state.loading) null else state.showcased
