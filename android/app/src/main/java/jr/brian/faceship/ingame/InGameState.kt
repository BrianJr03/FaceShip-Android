package jr.brian.faceship.ingame

/** What the run deck's panel shows above its two buttons. */
sealed interface InGamePanel {
    /** The mods this run. */
    data object Run : InGamePanel

    data object ConfirmQuit : InGamePanel

    /** Picking what went wrong; [saving] while the report is written. */
    data class Report(val problem: ProblemKind? = null, val saving: Boolean = false) : InGamePanel
}

/** How the last problem report went. */
sealed interface ReportStatus {
    data class Saved(val fileName: String) : ReportStatus
    data object Failed : ReportStatus
}

/** The bottom screen while the game runs. */
data class InGameUiState(
    val mods: ActiveMods = ActiveMods.Loading,
    val playedMillis: Long = 0L,
    val panel: InGamePanel = InGamePanel.Run,
    val quitting: Boolean = false,
    val reportStatus: ReportStatus? = null,
    /** One screen: the run deck is open over the game as the pause overlay. */
    val paused: Boolean = false,
    /** The touch controls are in use this run, so the pause overlay offers their layout editor. */
    val touchLayoutEditable: Boolean = false,
) {
    val confirmingQuit: Boolean get() = panel == InGamePanel.ConfirmQuit
}

sealed interface InGameIntent {
    /** One screen: open the run deck over the game. */
    data object Pause : InGameIntent

    /** Close the pause overlay, back to the game. */
    data object Resume : InGameIntent

    /** B in the pause overlay: out of a question first, else back to the game. */
    data object Back : InGameIntent

    /**
     * The system's Back (gesture, navigation bar, the Thor's Back key) from either screen: out of
     * a question first, else the pause overlay opens, or closes when open. Never ends the game.
     */
    data object SystemBack : InGameIntent

    /** The pause overlay's Touch controls: it closes as the layout editor opens over the game. */
    data object EditTouchLayout : InGameIntent

    data object RequestQuit : InGameIntent
    data object ConfirmQuit : InGameIntent
    data object CancelQuit : InGameIntent
    data object OpenReport : InGameIntent
    data class PickProblem(val problem: ProblemKind) : InGameIntent
    data object CancelReport : InGameIntent
    data object SaveReport : InGameIntent

    /** The report was written as [fileName], or could not be with null. */
    data class ReportWritten(val fileName: String?) : InGameIntent
}

/**
 * The next state for [intent]. Quit now when [InGameUiState.quitting] turns on; write the report
 * when the [InGamePanel.Report] panel starts saving.
 */
fun InGameUiState.reduce(intent: InGameIntent): InGameUiState {
    val report = panel as? InGamePanel.Report
    return when (intent) {
        InGameIntent.Pause -> if (quitting) this else copy(paused = true)
        InGameIntent.Resume -> if (report?.saving == true) this else copy(paused = false, panel = InGamePanel.Run)
        InGameIntent.Back -> when {
            !paused -> this
            confirmingQuit -> reduce(InGameIntent.CancelQuit)
            report != null -> reduce(InGameIntent.CancelReport)
            else -> reduce(InGameIntent.Resume)
        }
        InGameIntent.SystemBack -> when {
            quitting -> this
            confirmingQuit -> reduce(InGameIntent.CancelQuit)
            report != null -> reduce(InGameIntent.CancelReport)
            paused -> reduce(InGameIntent.Resume)
            else -> reduce(InGameIntent.Pause)
        }
        InGameIntent.EditTouchLayout -> if (paused && touchLayoutEditable && !quitting && panel == InGamePanel.Run) copy(paused = false) else this
        InGameIntent.RequestQuit -> if (quitting || report?.saving == true) this else copy(panel = InGamePanel.ConfirmQuit)
        InGameIntent.CancelQuit -> if (confirmingQuit) copy(panel = InGamePanel.Run) else this
        // The overlay closes first so the game has focus back (SDL resumes) to hear the quit.
        InGameIntent.ConfirmQuit -> if (confirmingQuit) copy(panel = InGamePanel.Run, quitting = true, paused = false) else this
        InGameIntent.OpenReport -> if (quitting || panel != InGamePanel.Run) this else copy(panel = InGamePanel.Report(), reportStatus = null)
        is InGameIntent.PickProblem -> if (report == null || report.saving) this else copy(panel = report.copy(problem = intent.problem))
        InGameIntent.CancelReport -> if (report == null || report.saving) this else copy(panel = InGamePanel.Run)
        InGameIntent.SaveReport -> if (report?.problem == null || report.saving) this else copy(panel = report.copy(saving = true))
        is InGameIntent.ReportWritten -> if (report?.saving != true) {
            this
        } else {
            copy(
                panel = InGamePanel.Run,
                reportStatus = intent.fileName?.let(ReportStatus::Saved) ?: ReportStatus.Failed,
            )
        }
    }
}

/** True when [intent] took [before] into saving a report, so the report should be written now. */
fun startsSaving(before: InGameUiState, after: InGameUiState): Boolean =
    (after.panel as? InGamePanel.Report)?.saving == true && (before.panel as? InGamePanel.Report)?.saving != true
