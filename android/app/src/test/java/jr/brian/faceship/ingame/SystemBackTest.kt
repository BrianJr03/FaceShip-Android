package jr.brian.faceship.ingame

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SystemBackTest {

    @Test
    fun `back while playing opens pause`() {
        val paused = InGameUiState().reduce(InGameIntent.SystemBack)
        assertTrue(paused.paused)
        assertEquals(InGamePanel.Run, paused.panel)
    }

    @Test
    fun `back while paused goes back to the game, the same as the overlay's resume`() {
        val paused = InGameUiState(paused = true)
        assertEquals(paused.reduce(InGameIntent.Resume), paused.reduce(InGameIntent.SystemBack))
        assertFalse(paused.reduce(InGameIntent.SystemBack).paused)
    }

    @Test
    fun `back on the quit question closes it and stays paused`() {
        val asking = InGameUiState(paused = true).reduce(InGameIntent.RequestQuit)
        val back = asking.reduce(InGameIntent.SystemBack)
        assertEquals(InGamePanel.Run, back.panel)
        assertTrue(back.paused)
        assertFalse(back.quitting)
    }

    @Test
    fun `back on the report closes it and stays paused`() {
        val reporting = InGameUiState(paused = true).reduce(InGameIntent.OpenReport).reduce(InGameIntent.PickProblem(ProblemKind.Slow))
        val back = reporting.reduce(InGameIntent.SystemBack)
        assertEquals(InGamePanel.Run, back.panel)
        assertTrue(back.paused)
    }

    @Test
    fun `back on the bottom screen's question closes it without pausing`() {
        val asking = InGameUiState().reduce(InGameIntent.RequestQuit)
        val back = asking.reduce(InGameIntent.SystemBack)
        assertEquals(InGamePanel.Run, back.panel)
        assertFalse(back.paused)
    }

    @Test
    fun `back waits while a report is being saved`() {
        val saving = InGameUiState(paused = true)
            .reduce(InGameIntent.OpenReport)
            .reduce(InGameIntent.PickProblem(ProblemKind.Other))
            .reduce(InGameIntent.SaveReport)
        assertEquals(saving, saving.reduce(InGameIntent.SystemBack))
    }

    @Test
    fun `back never quits and does nothing once quitting`() {
        val quitting = InGameUiState(paused = true).reduce(InGameIntent.RequestQuit).reduce(InGameIntent.ConfirmQuit)
        assertTrue(quitting.quitting)
        assertEquals(quitting, quitting.reduce(InGameIntent.SystemBack))
        assertFalse(InGameUiState().reduce(InGameIntent.SystemBack).quitting)
    }

    @Test
    fun `back twice pauses and resumes`() {
        val state = InGameUiState().reduce(InGameIntent.SystemBack).reduce(InGameIntent.SystemBack)
        assertFalse(state.paused)
        assertEquals(InGamePanel.Run, state.panel)
    }
}
