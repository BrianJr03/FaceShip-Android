package jr.brian.faceship.deck

import android.view.KeyEvent
import androidx.annotation.StringRes
import androidx.compose.runtime.Immutable
import jr.brian.faceship.R

/** The control deck's tabs, in L1/R1 order. The top screen shows the selected one's content. */
enum class DeckTab(@param:StringRes val labelRes: Int) {
    Loadout(R.string.deck_tab_loadout),
    Discover(R.string.deck_tab_discover),
    Settings(R.string.deck_tab_settings),
}

@Immutable
data class DeckUiState(val tab: DeckTab = DeckTab.Loadout)

sealed interface DeckIntent {
    data class Select(val tab: DeckTab) : DeckIntent

    /** R1: the next tab, wrapping from the last to the first. */
    data object Next : DeckIntent

    /** L1: the previous tab, wrapping from the first to the last. */
    data object Previous : DeckIntent
}

fun DeckUiState.reduce(intent: DeckIntent): DeckUiState = when (intent) {
    is DeckIntent.Select -> copy(tab = intent.tab)
    DeckIntent.Next -> copy(tab = tab.step(1))
    DeckIntent.Previous -> copy(tab = tab.step(-1))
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
