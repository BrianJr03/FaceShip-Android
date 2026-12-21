package jr.brian.faceship.safemode

import androidx.compose.runtime.Immutable

@Immutable
data class SafeModeUiState(
    /** The last game run crashed and the player hasn't dealt with it yet. */
    val crash: LastCrash? = null,
    /** The last mod turned on, whether or not it is still on. */
    val lastEnabledMod: String? = null,
    /** The report open for reading. */
    val report: ReportView? = null,
)

@Immutable
sealed interface ReportView {
    data class Shown(val report: CrashReport) : ReportView

    /** [reason] is the system's English text. */
    data class Failed(val name: String, val reason: String?) : ReportView
}

sealed interface SafeModeIntent {
    /** Looks for a crash of the last run: on every resume, such as back from the game. */
    data object Check : SafeModeIntent

    /** Starts the game; with [noMods] this once without mods, the saved list unchanged. */
    data class Play(val noMods: Boolean) : SafeModeIntent

    /** Turns off [name] (the last mod turned on) and puts the crash behind. */
    data class TurnOffMod(val name: String) : SafeModeIntent

    data object ViewReport : SafeModeIntent

    data object CloseReport : SafeModeIntent

    data object Dismiss : SafeModeIntent
}

sealed interface SafeModeEffect {
    /** The launch is recorded; start the game. */
    data class StartGame(val noMods: Boolean) : SafeModeEffect

    /** For the mods list to turn [name] off. */
    data class TurnOffMod(val name: String) : SafeModeEffect
}
