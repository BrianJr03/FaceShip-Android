package jr.brian.faceship.ingame

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class InGameStateTest {

    @Test
    fun `touch controls in the pause overlay close it for the editor, only while they are in use`() {
        val paused = InGameUiState(paused = true, touchLayoutEditable = true)
        assertFalse(paused.reduce(InGameIntent.EditTouchLayout).paused)
        val notInUse = InGameUiState(paused = true)
        assertEquals(notInUse, notInUse.reduce(InGameIntent.EditTouchLayout))
        val playing = InGameUiState(touchLayoutEditable = true)
        assertEquals(playing, playing.reduce(InGameIntent.EditTouchLayout))
        val asking = paused.reduce(InGameIntent.RequestQuit)
        assertEquals(asking, asking.reduce(InGameIntent.EditTouchLayout))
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
        assertEquals(quitting, quitting.reduce(InGameIntent.OpenReport))
    }

    @Test
    fun `confirm without asking does nothing`() {
        assertFalse(InGameUiState().reduce(InGameIntent.ConfirmQuit).quitting)
    }

    @Test
    fun `a report saves only once a problem is picked`() {
        val open = InGameUiState(reportStatus = ReportStatus.Failed).reduce(InGameIntent.OpenReport)
        assertEquals(InGamePanel.Report(), open.panel)
        assertNull(open.reportStatus)
        assertEquals(open, open.reduce(InGameIntent.SaveReport))
        val picked = open.reduce(InGameIntent.PickProblem(ProblemKind.Sound))
        val saving = picked.reduce(InGameIntent.SaveReport)
        assertTrue(startsSaving(picked, saving))
        assertFalse(startsSaving(saving, saving.reduce(InGameIntent.SaveReport)))
    }

    @Test
    fun `while saving the choice, cancel and quit wait`() {
        val saving = InGameUiState()
            .reduce(InGameIntent.OpenReport)
            .reduce(InGameIntent.PickProblem(ProblemKind.Graphics))
            .reduce(InGameIntent.SaveReport)
        assertEquals(saving, saving.reduce(InGameIntent.CancelReport))
        assertEquals(saving, saving.reduce(InGameIntent.PickProblem(ProblemKind.Other)))
        assertEquals(saving, saving.reduce(InGameIntent.RequestQuit))
    }

    @Test
    fun `a written report returns to the run with its status`() {
        val saving = InGameUiState(panel = InGamePanel.Report(ProblemKind.Mod, saving = true))
        val saved = saving.reduce(InGameIntent.ReportWritten("report-20261221-101500.txt"))
        assertEquals(InGamePanel.Run, saved.panel)
        assertEquals(ReportStatus.Saved("report-20261221-101500.txt"), saved.reportStatus)
        assertEquals(ReportStatus.Failed, saving.reduce(InGameIntent.ReportWritten(null)).reportStatus)
    }

    @Test
    fun `cancel leaves the report`() {
        val open = InGameUiState().reduce(InGameIntent.OpenReport).reduce(InGameIntent.PickProblem(ProblemKind.Slow))
        assertEquals(InGamePanel.Run, open.reduce(InGameIntent.CancelReport).panel)
    }

    @Test
    fun `pause opens the overlay and resume closes it`() {
        val paused = InGameUiState().reduce(InGameIntent.Pause)
        assertTrue(paused.paused)
        assertFalse(paused.reduce(InGameIntent.Resume).paused)
    }

    @Test
    fun `back in the overlay leaves a question first, then the overlay`() {
        val asking = InGameUiState().reduce(InGameIntent.Pause).reduce(InGameIntent.RequestQuit)
        val stillPaused = asking.reduce(InGameIntent.Back)
        assertTrue(stillPaused.paused)
        assertFalse(stillPaused.confirmingQuit)
        assertFalse(stillPaused.reduce(InGameIntent.Back).paused)

        val reporting = InGameUiState().reduce(InGameIntent.Pause).reduce(InGameIntent.OpenReport)
        val backFromReport = reporting.reduce(InGameIntent.Back)
        assertTrue(backFromReport.paused)
        assertEquals(InGamePanel.Run, backFromReport.panel)
    }

    @Test
    fun `back does nothing without the overlay`() {
        val asking = InGameUiState().reduce(InGameIntent.RequestQuit)
        assertEquals(asking, asking.reduce(InGameIntent.Back))
    }

    @Test
    fun `confirming quit closes the overlay so the game hears it`() {
        val quitting = InGameUiState()
            .reduce(InGameIntent.Pause)
            .reduce(InGameIntent.RequestQuit)
            .reduce(InGameIntent.ConfirmQuit)
        assertTrue(quitting.quitting)
        assertFalse(quitting.paused)
        assertFalse(quitting.reduce(InGameIntent.Pause).paused)
    }

    @Test
    fun `the overlay stays while a report saves`() {
        val saving = InGameUiState(paused = true, panel = InGamePanel.Report(ProblemKind.Mod, saving = true))
        assertEquals(saving, saving.reduce(InGameIntent.Resume))
        assertEquals(saving, saving.reduce(InGameIntent.Back))
    }
}
