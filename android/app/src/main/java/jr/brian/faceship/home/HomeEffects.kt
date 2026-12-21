package jr.brian.faceship.home

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LifecycleStartEffect
import jr.brian.faceship.safemode.SafeModeEffect
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeViewModel

/** Zip, 7z and rar types as file managers label them; some only say octet-stream. */
private val ARCHIVE_TYPES = arrayOf(
    "application/zip",
    "application/x-zip-compressed",
    "application/x-zip",
    "application/x-7z-compressed",
    "application/vnd.rar",
    "application/x-rar-compressed",
    "application/x-rar",
    "application/octet-stream",
)

/**
 * The home screen's effects, for the activity's top level so they run whichever tab shows: reloads
 * and looks for a crash on every resume (such as back from the game) and whenever [refreshKey]
 * changes, checks the Galaxy theme's art on every resume, watches for game files arriving while started, opens the file picker, and sends every Play through [safeMode], which records the launch.
 * After an import that made mods, [onImported] (the deck goes to Loadout, where the new mod shows).
 * A Play while setup is incomplete calls [onOpenSetup] instead of [onPlay].
 */
@Composable
fun HomeEffects(
    viewModel: ModsViewModel,
    safeMode: SafeModeViewModel,
    onPlay: (noMods: Boolean) -> Unit,
    onImported: () -> Unit = {},
    onOpenSetup: () -> Unit = {},
    refreshKey: Any? = null,
) {
    val currentOnPlay by rememberUpdatedState(onPlay)
    val currentOnOpenSetup by rememberUpdatedState(onOpenSetup)
    val currentOnImported by rememberUpdatedState(onImported)
    LifecycleResumeEffect(viewModel, refreshKey) {
        viewModel.onIntent(ModsIntent.Refresh)
        safeMode.onIntent(SafeModeIntent.Check)
        onPauseOrDispose { }
    }
    LifecycleResumeEffect(viewModel) {
        viewModel.onIntent(ModsIntent.Resumed)
        onPauseOrDispose { }
    }
    LifecycleStartEffect(viewModel) {
        viewModel.onIntent(ModsIntent.WatchGameFiles(on = true))
        onStopOrDispose { viewModel.onIntent(ModsIntent.WatchGameFiles(on = false)) }
    }
    LaunchedEffect(safeMode) {
        safeMode.effects.collect { effect ->
            when (effect) {
                is SafeModeEffect.StartGame -> currentOnPlay(effect.noMods)
                is SafeModeEffect.TurnOffMod -> viewModel.onIntent(ModsIntent.TurnOff(effect.name))
            }
        }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) viewModel.onIntent(ModsIntent.Import(uri.toString()))
    }
    LaunchedEffect(viewModel) {
        viewModel.effects.collect { effect ->
            when (effect) {
                ModsEffect.StartGame -> safeMode.onIntent(SafeModeIntent.Play(noMods = false))
                ModsEffect.PickArchive -> picker.launch(ARCHIVE_TYPES)
                ModsEffect.Imported -> currentOnImported()
                ModsEffect.OpenSetup -> currentOnOpenSetup()
            }
        }
    }
}
