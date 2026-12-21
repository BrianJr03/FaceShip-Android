package jr.brian.faceship.browse

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The deck's Install card scrolls into view as an install moves on, without focus (T48). */
class DeckCardInViewTest {

    private val target = InstallTarget(1, "mod", "file")
    private val idle = ModDetailsUiState()
    private val downloading = ModDetailsUiState(install = InstallStatus.Downloading(1, 10, 100), installTarget = target)
    private val extracting = ModDetailsUiState(install = InstallStatus.Installing(1), installTarget = target)
    private val ready = ModDetailsUiState(
        install = InstallStatus.Installed(1, listOf("mod")),
        installTarget = target,
        readyToPlay = true,
    )
    private val dismissed = ready.copy(readyToPlay = false)

    @Test
    fun `the offer after an install comes into view`() {
        assertTrue(deckCardComesIntoView(extracting.deckCardPhase, ready.deckCardPhase))
        assertTrue(deckCardComesIntoView(downloading.deckCardPhase, ready.deckCardPhase))
    }

    @Test
    fun `each step of an install comes into view`() {
        assertTrue(deckCardComesIntoView(idle.deckCardPhase, downloading.deckCardPhase))
        assertTrue(deckCardComesIntoView(downloading.deckCardPhase, extracting.deckCardPhase))
        assertTrue(deckCardComesIntoView(ready.deckCardPhase, dismissed.deckCardPhase))
    }

    @Test
    fun `download progress does not scroll again`() {
        val later = downloading.copy(install = InstallStatus.Downloading(1, 90, 100))
        assertFalse(deckCardComesIntoView(downloading.deckCardPhase, later.deckCardPhase))
    }

    @Test
    fun `opening the tab scrolls only to a running install or its offer`() {
        assertFalse(deckCardComesIntoView(null, idle.deckCardPhase))
        assertFalse(deckCardComesIntoView(null, dismissed.deckCardPhase))
        assertTrue(deckCardComesIntoView(null, downloading.deckCardPhase))
        assertTrue(deckCardComesIntoView(null, ready.deckCardPhase))
    }
}
