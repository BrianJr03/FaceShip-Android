package jr.brian.faceship.ingame

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ActiveModsTest {

    private val installed = Result.success(listOf("Alpha", "Beta", "Gamma"))

    @Test
    fun `a no-mods run shows none whatever is enabled`() {
        assertEquals(ActiveMods.None, ActiveMods.resolve(true, Result.success(listOf("Alpha")), installed))
        assertEquals(ActiveMods.None, ActiveMods.resolve(true, Result.failure(Exception()), installed))
    }

    @Test
    fun `enabled mods are shown in load order`() {
        assertEquals(
            ActiveMods.On(listOf("Gamma", "Alpha")),
            ActiveMods.resolve(false, Result.success(listOf("Gamma", "Alpha")), installed),
        )
    }

    @Test
    fun `nothing enabled is none`() {
        assertEquals(ActiveMods.None, ActiveMods.resolve(false, Result.success(emptyList()), installed))
    }

    @Test
    fun `missing folders and paths are left out as the game skips them`() {
        assertEquals(
            ActiveMods.On(listOf("Beta")),
            ActiveMods.resolve(false, Result.success(listOf("Gone", "../Alpha", "a/b", "..", "Beta")), installed),
        )
        assertEquals(ActiveMods.None, ActiveMods.resolve(false, Result.success(listOf("Gone")), installed))
    }

    @Test
    fun `an unreadable folder list keeps the enabled list`() {
        assertEquals(
            ActiveMods.On(listOf("Gone", "Beta")),
            ActiveMods.resolve(false, Result.success(listOf("Gone", "Beta")), Result.failure(Exception())),
        )
    }

    @Test
    fun `an unreadable enabled list is unknown`() {
        assertEquals(ActiveMods.Unknown, ActiveMods.resolve(false, Result.failure(Exception()), installed))
    }

    @Test
    fun `quit asks first and cancel keeps playing`() {
        val asking = InGameUiState().reduce(InGameIntent.RequestQuit)
        assertTrue(asking.confirmingQuit)
        val canceled = asking.reduce(InGameIntent.CancelQuit)
        assertFalse(canceled.confirmingQuit || canceled.quitting)
    }

    @Test
    fun `confirming quits once`() {
        val quitting = InGameUiState().reduce(InGameIntent.RequestQuit).reduce(InGameIntent.ConfirmQuit)
        assertTrue(quitting.quitting)
        assertFalse(quitting.confirmingQuit)
        assertFalse(quitting.reduce(InGameIntent.RequestQuit).confirmingQuit)
    }
}
