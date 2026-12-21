package jr.brian.faceship.home

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.drivers.DriverStartupCrash
import jr.brian.faceship.drivers.StartupCrashKind
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.system.DialogSystemBarsHidden
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Every Play from the home screen goes through [viewModel]: it starts the game with [onStartGame]
 * at once, or first asks about a custom driver whose last start crashed. Composed in the
 * activity's own window, so the dialog takes the gamepad on the top screen with two screens and
 * on the only one with one.
 */
@Composable
fun DriverPromptEffects(
    viewModel: DriverPromptViewModel,
    onStartGame: (noMods: Boolean, systemDriverOnce: Boolean) -> Unit,
) {
    val currentOnStartGame by rememberUpdatedState(onStartGame)
    LaunchedEffect(viewModel) {
        viewModel.effects.collect { effect ->
            when (effect) {
                is DriverPromptEffect.StartGame -> currentOnStartGame(effect.noMods, effect.systemDriverOnce)
            }
        }
    }
    val state by viewModel.state.collectAsStateWithLifecycle()
    state.prompt?.let { prompt -> DriverCrashDialog(prompt = prompt, onIntent = viewModel::onIntent) }
}

/** The question over the screen; Back closes it without starting the game. */
@Composable
fun DriverCrashDialog(prompt: DriverPrompt, onIntent: (DriverPromptIntent) -> Unit) {
    Dialog(onDismissRequest = { onIntent(DriverPromptIntent.Dismiss) }) {
        DialogSystemBarsHidden()
        DriverCrashContent(prompt = prompt, onIntent = onIntent)
    }
}

/**
 * Keep the driver is first and focused: on the AYN Thor the system's own driver is the one that
 * fails, so pressing A straight through never trades a one-off crash for a certain one.
 */
@Composable
fun DriverCrashContent(
    prompt: DriverPrompt,
    onIntent: (DriverPromptIntent) -> Unit,
    modifier: Modifier = Modifier,
    takeFocus: Boolean = true,
) {
    val colors = FsTheme.colors
    val spacing = FsTheme.spacing
    val first = remember { FocusRequester() }
    if (takeFocus) {
        LaunchedEffect(Unit) { runCatching { first.requestFocus() } }
    }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(FsTheme.shapes.large)
            .background(colors.surface)
            .verticalScroll(rememberScrollState())
            .padding(spacing.xl),
        verticalArrangement = Arrangement.spacedBy(spacing.md),
    ) {
        Text(
            text = stringResource(R.string.driver_crash_title, prompt.driverName),
            style = FsTheme.typography.title,
            color = colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        Text(text = driverCrashReason(prompt.crash), style = FsTheme.typography.body, color = colors.textSecondary)
        Text(
            text = stringResource(R.string.driver_crash_message, prompt.driverName),
            style = FsTheme.typography.body,
            color = colors.textSecondary,
        )
        FsButton(
            text = stringResource(R.string.driver_crash_keep, prompt.driverName),
            onClick = { onIntent(DriverPromptIntent.KeepDriver) },
            modifier = Modifier.fillMaxWidth().padding(top = spacing.sm).focusRequester(first),
        )
        FsButton(
            text = stringResource(R.string.driver_crash_use_system),
            onClick = { onIntent(DriverPromptIntent.UseSystemOnce) },
            style = FsButtonStyle.Secondary,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/** Why the last start counts as a crash, as one sentence (Settings shows it too). */
@Composable
fun driverCrashReason(crash: DriverStartupCrash): String = when (crash.kind) {
    StartupCrashKind.Crash -> stringResource(R.string.driver_crash_reason_crash)
    StartupCrashKind.NativeCrash -> stringResource(R.string.driver_crash_reason_native)
    StartupCrashKind.NotResponding -> stringResource(R.string.driver_crash_reason_anr)
    StartupCrashKind.InitFailed -> stringResource(R.string.driver_crash_reason_init)
    StartupCrashKind.Signal -> stringResource(R.string.driver_crash_reason_signal, crash.status)
    StartupCrashKind.ExitCode -> stringResource(R.string.driver_crash_reason_exit, crash.status)
}

@FsPreviews
@Composable
private fun DriverCrashContentPreview() {
    FsTheme {
        DriverCrashContent(
            prompt = DriverPrompt(
                driverName = PREVIEW_DRIVER_NAME,
                crash = DriverStartupCrash(driverId = PREVIEW_DRIVER_ID, atMillis = 0L, kind = StartupCrashKind.NativeCrash, status = 11),
                noMods = false,
            ),
            onIntent = {},
            takeFocus = false,
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DriverCrashContentExitCodePreview() {
    FsTheme {
        DriverCrashContent(
            prompt = DriverPrompt(
                driverName = PREVIEW_DRIVER_NAME,
                crash = DriverStartupCrash(driverId = PREVIEW_DRIVER_ID, atMillis = 0L, kind = StartupCrashKind.ExitCode, status = 1),
                noMods = true,
            ),
            onIntent = {},
            takeFocus = false,
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

private const val PREVIEW_DRIVER_ID = "mesa-turnip-25-1-0"
private const val PREVIEW_DRIVER_NAME = "Mesa Turnip 25.1.0"
