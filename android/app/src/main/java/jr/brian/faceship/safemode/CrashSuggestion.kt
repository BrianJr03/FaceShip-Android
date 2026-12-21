package jr.brian.faceship.safemode

import androidx.annotation.StringRes
import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem

/**
 * The mod a crash most likely came from, while it is still on: the last one turned on, else the
 * only one on. Null when neither applies. Only ever suggested: nothing turns off until the player
 * picks Turn off.
 */
fun suspectMod(lastEnabledMod: String?, mods: List<ModItem>): String? {
    val on = mods.filter { it.enabled }
    return lastEnabledMod?.takeIf { name -> on.any { it.name == name } }
        ?: on.singleOrNull()?.name
}

/** What the crash card offers after a crash, safest action first. */
data class CrashSuggestion(
    /** The mod the deck shows as suggested off; still on until the player confirms. */
    val suspect: String?,
    val modsOn: Boolean,
    val actions: List<CrashAction>,
)

/**
 * Safest first, which takes focus: play once without mods (nothing saved changes; while any are
 * on and the game can start), then turn off the [suspectMod], then keep the mods as they are
 * (Dismiss when none are on), then read the report when the game wrote one.
 */
fun crashSuggestion(
    lastEnabledMod: String?,
    mods: List<ModItem>,
    canPlay: Boolean,
    hasReport: Boolean,
): CrashSuggestion {
    val suspect = suspectMod(lastEnabledMod, mods)
    val modsOn = mods.any { it.enabled }
    val actions = buildList {
        if (modsOn && canPlay) add(CrashAction(R.string.safe_mode_play_without_mods, SafeModeIntent.Play(noMods = true)))
        if (suspect != null) add(CrashAction(R.string.safe_mode_turn_off, SafeModeIntent.TurnOffMod(suspect), suspect))
        add(CrashAction(if (modsOn) R.string.safe_mode_keep_mods else R.string.safe_mode_dismiss, SafeModeIntent.Dismiss))
        if (hasReport) add(CrashAction(R.string.safe_mode_view_report, SafeModeIntent.ViewReport))
    }
    return CrashSuggestion(suspect = suspect, modsOn = modsOn, actions = actions)
}

/** One card button: its label (with [labelArg] when the label names a mod) and what it does. */
data class CrashAction(
    @param:StringRes val labelRes: Int,
    val intent: SafeModeIntent,
    val labelArg: String? = null,
)
