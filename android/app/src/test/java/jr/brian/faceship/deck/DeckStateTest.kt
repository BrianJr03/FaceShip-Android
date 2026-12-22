package jr.brian.faceship.deck

import android.view.KeyEvent
import androidx.lifecycle.SavedStateHandle
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DeckStateTest {

    @Test
    fun selectPicksTheTab() {
        assertEquals(DeckTab.Settings, DeckUiState().reduce(DeckIntent.Select(DeckTab.Settings)).tab)
    }

    @Test
    fun nextStepsAndWrapsToTheFirst() {
        val discover = DeckUiState().reduce(DeckIntent.Next)
        val cheats = discover.reduce(DeckIntent.Next)
        val settings = cheats.reduce(DeckIntent.Next)
        assertEquals(DeckTab.Discover, discover.tab)
        assertEquals(DeckTab.Cheats, cheats.tab)
        assertEquals(DeckTab.Settings, settings.tab)
        assertEquals(DeckTab.Loadout, settings.reduce(DeckIntent.Next).tab)
    }

    @Test
    fun previousWrapsToTheLast() {
        val settings = DeckUiState().reduce(DeckIntent.Previous)
        assertEquals(DeckTab.Settings, settings.tab)
        assertEquals(DeckTab.Cheats, settings.reduce(DeckIntent.Previous).tab)
    }

    @Test
    fun theKeyboardOpensOnlyOnDiscoverAndClosesWithATabChange() {
        val discover = DeckUiState(tab = DeckTab.Discover)
        val typing = discover.reduce(DeckIntent.Typing(true))
        assertTrue(typing.typing)
        assertFalse(DeckUiState().reduce(DeckIntent.Typing(true)).typing)
        assertFalse(typing.reduce(DeckIntent.Typing(false)).typing)
        assertFalse(typing.reduce(DeckIntent.Next).typing)
        assertFalse(typing.reduce(DeckIntent.Previous).typing)
        assertFalse(typing.reduce(DeckIntent.Select(DeckTab.Loadout)).typing)
        assertTrue(typing.reduce(DeckIntent.Select(DeckTab.Discover)).typing)
    }

    @Test
    fun shoulderButtonsSwitchTabsAndStartPlays() {
        assertEquals(DeckKey.PreviousTab, DeckKeys.of(KeyEvent.KEYCODE_BUTTON_L1))
        assertEquals(DeckKey.NextTab, DeckKeys.of(KeyEvent.KEYCODE_BUTTON_R1))
        assertEquals(DeckKey.Play, DeckKeys.of(KeyEvent.KEYCODE_BUTTON_START))
        assertNull(DeckKeys.of(KeyEvent.KEYCODE_BUTTON_A))
        assertNull(DeckKeys.of(KeyEvent.KEYCODE_BUTTON_L2))
    }

    @Test
    fun viewModelSharesTheTabAndKeepsItInSavedState() {
        val saved = SavedStateHandle()
        val deck = DeckViewModel(saved)
        deck.onIntent(DeckIntent.Next)
        assertEquals(DeckTab.Discover, deck.state.value.tab)
        assertEquals(DeckTab.Discover, DeckViewModel(saved).state.value.tab)
    }

    @Test
    fun viewModelStartsOnLoadout() {
        assertEquals(DeckTab.Loadout, DeckViewModel(SavedStateHandle()).state.value.tab)
    }

    @Test
    fun playCountsOnlyTheModsThatAreOn() {
        val state = ModsUiState(
            loading = false,
            mods = listOf(
                ModItem("a", enabled = true, position = 1),
                ModItem("b", enabled = true, position = 2),
                ModItem("c", enabled = false),
            ),
        )
        assertEquals(2, state.enabledCount)
        assertEquals(0, ModsUiState(loading = false).enabledCount)
    }
}
