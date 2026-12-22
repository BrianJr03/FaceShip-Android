package jr.brian.faceship.deck

import android.view.KeyEvent
import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import jr.brian.faceship.R

/** The control deck's tabs, in L1/R1 order. The top screen shows the selected one's content. */
enum class DeckTab(@param:StringRes val labelRes: Int) {
    Loadout(R.string.deck_tab_loadout),
    Discover(R.string.deck_tab_discover),
    Cheats(R.string.deck_tab_cheats),
    Settings(R.string.deck_tab_settings),
}

/**
 * The selected [tab], and whether Discover's search keyboard is open ([typing]), when the deck's
 * Import and Play row steps aside so the field and every key fit.
 */
@Immutable
data class DeckUiState(val tab: DeckTab = DeckTab.Loadout, val typing: Boolean = false)

sealed interface DeckIntent {
    data class Select(val tab: DeckTab) : DeckIntent

    /** R1: the next tab, wrapping from the last to the first. */
    data object Next : DeckIntent

    /** L1: the previous tab, wrapping from the first to the last. */
    data object Previous : DeckIntent

    /** Discover's search keyboard opened or closed. */
    data class Typing(val on: Boolean) : DeckIntent
}

fun DeckUiState.reduce(intent: DeckIntent): DeckUiState = when (intent) {
    is DeckIntent.Select -> copy(tab = intent.tab, typing = typing && intent.tab == tab)
    DeckIntent.Next -> copy(tab = tab.step(1), typing = false)
    DeckIntent.Previous -> copy(tab = tab.step(-1), typing = false)
    is DeckIntent.Typing -> copy(typing = intent.on && tab == DeckTab.Discover)
}

private fun DeckTab.step(by: Int): DeckTab {
    val tabs = DeckTab.entries
    return tabs[(ordinal + by).mod(tabs.size)]
}

/** Gamepad buttons the deck answers from anywhere on the top screen. */
enum class DeckKey {
    PreviousTab,
    NextTab,
    Play,

    /** Select: gamepad focus to the rail or back to the showcase (one screen only). */
    SwitchPane,
    ;

    /** False when the window should get the key as usual: Select while the deck has its own screen. */
    fun answeredWith(deckShowing: Boolean): Boolean = this != SwitchPane || !deckShowing
}

object DeckKeys {
    fun of(keyCode: Int): DeckKey? = when (keyCode) {
        KeyEvent.KEYCODE_BUTTON_L1 -> DeckKey.PreviousTab
        KeyEvent.KEYCODE_BUTTON_R1 -> DeckKey.NextTab
        KeyEvent.KEYCODE_BUTTON_START -> DeckKey.Play
        KeyEvent.KEYCODE_BUTTON_SELECT -> DeckKey.SwitchPane
        else -> null
    }
}
