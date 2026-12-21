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
        assertTrue(deckCardComesIntoView(extracting.deckCardPhase(rail = false), ready.deckCardPhase(rail = false)))
        assertTrue(deckCardComesIntoView(downloading.deckCardPhase(rail = false), ready.deckCardPhase(rail = false)))
    }

    @Test
    fun `each step of an install comes into view`() {
        assertTrue(deckCardComesIntoView(idle.deckCardPhase(rail = false), downloading.deckCardPhase(rail = false)))
        assertTrue(deckCardComesIntoView(downloading.deckCardPhase(rail = false), extracting.deckCardPhase(rail = false)))
        assertTrue(deckCardComesIntoView(ready.deckCardPhase(rail = false), dismissed.deckCardPhase(rail = false)))
    }

    @Test
    fun `download progress does not scroll again`() {
        val later = downloading.copy(install = InstallStatus.Downloading(1, 90, 100))
        assertFalse(deckCardComesIntoView(downloading.deckCardPhase(rail = false), later.deckCardPhase(rail = false)))
    }

    @Test
    fun `opening the tab scrolls only to a running install or its offer`() {
        assertFalse(deckCardComesIntoView(null, idle.deckCardPhase(rail = false)))
        assertFalse(deckCardComesIntoView(null, dismissed.deckCardPhase(rail = false)))
        assertTrue(deckCardComesIntoView(null, downloading.deckCardPhase(rail = false)))
        assertTrue(deckCardComesIntoView(null, ready.deckCardPhase(rail = false)))
    }

    @Test
    fun `on the rail the offer has no card of its own, so it neither scrolls nor its answer does`() {
        assertFalse(deckCardComesIntoView(null, ready.deckCardPhase(rail = true)))
        assertFalse(deckCardComesIntoView(ready.deckCardPhase(rail = true), dismissed.deckCardPhase(rail = true)))
    }

    @Test
    fun `on the rail each step of an install still comes into view`() {
        assertTrue(deckCardComesIntoView(idle.deckCardPhase(rail = true), downloading.deckCardPhase(rail = true)))
        assertTrue(deckCardComesIntoView(downloading.deckCardPhase(rail = true), extracting.deckCardPhase(rail = true)))
        assertTrue(deckCardComesIntoView(extracting.deckCardPhase(rail = true), ready.deckCardPhase(rail = true)))
        assertTrue(deckCardComesIntoView(null, downloading.deckCardPhase(rail = true)))
    }
}
