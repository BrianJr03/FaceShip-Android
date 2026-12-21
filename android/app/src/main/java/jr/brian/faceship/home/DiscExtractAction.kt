package jr.brian.faceship.home

import android.text.format.Formatter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.disc.DiscProblem
import jr.brian.faceship.disc.ExtractProgress
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.focus.FocusHandoff
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Any type: file managers label .rvz, .wia, .wbfs and key files in many ways (or not at all). */
private val ANY_TYPE = arrayOf("*/*")

/**
 * The setup checklist's game files action: Extract from a disc image (the system file picker),
 * the key file step for an encrypted image, progress and Cancel, and how the last try ended. A
 * focused button that goes away hands focus to the next step's main button.
 */
@Composable
fun DiscExtractAction(state: DiscExtractUiState, onIntent: (DiscExtractIntent) -> Unit, modifier: Modifier = Modifier) {
    val extractFocus = remember { FocusRequester() }
    val keyFocus = remember { FocusRequester() }
    val cancelFocus = remember { FocusRequester() }
    val handoff = remember { FocusHandoff() }
    val layout = state.step::class
    handoff.layout = layout
    LaunchedEffect(layout) {
        withFrameNanos { }
        handoff.settle()
    }
    val target by rememberUpdatedState(
        when (state.step) {
            DiscStep.Idle -> extractFocus
            DiscStep.NeedsKey -> keyFocus
            DiscStep.Checking, is DiscStep.Extracting -> cancelFocus
        },
    )
    LaunchedEffect(handoff.dropped) {
        if (handoff.dropped == 0) return@LaunchedEffect
        withFrameNanos { }
        runCatching { target.requestFocus() }
    }
    KeepScreenOn(on = state.busy)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .onFocusChanged { handoff.onFocusChanged(it.hasFocus) },
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        when (val step = state.step) {
            DiscStep.Idle -> {
                Text(
                    text = stringResource(R.string.disc_how_to),
                    style = FsTheme.typography.label,
                    color = FsTheme.colors.textSecondary,
                )
                FsButton(
                    text = stringResource(R.string.disc_extract),
                    onClick = { onIntent(DiscExtractIntent.PickImage) },
                    style = FsButtonStyle.Secondary,
                    modifier = Modifier.focusRequester(extractFocus),
                )
            }
            DiscStep.NeedsKey -> KeyStep(onIntent = onIntent, keyFocus = keyFocus)
            DiscStep.Checking -> BusyStep(progress = null, onIntent = onIntent, cancelFocus = cancelFocus)
            is DiscStep.Extracting -> BusyStep(progress = step.progress, onIntent = onIntent, cancelFocus = cancelFocus)
        }
        state.outcome?.let { DiscOutcomeBanner(it) }
    }
}

@Composable
private fun KeyStep(onIntent: (DiscExtractIntent) -> Unit, keyFocus: FocusRequester) {
    StatusBanner(
        tone = StatusTone.Info,
        title = stringResource(R.string.disc_key_title),
        message = stringResource(R.string.disc_key_message),
    )
    FsButton(
        text = stringResource(R.string.disc_choose_key),
        onClick = { onIntent(DiscExtractIntent.PickKey) },
        style = FsButtonStyle.Secondary,
        modifier = Modifier.focusRequester(keyFocus),
    )
    FsButton(
        text = stringResource(R.string.disc_cancel),
        onClick = { onIntent(DiscExtractIntent.Cancel) },
        style = FsButtonStyle.Secondary,
    )
}

/** [progress] null while the image is read, before any file is written. */
@Composable
private fun BusyStep(progress: ExtractProgress?, onIntent: (DiscExtractIntent) -> Unit, cancelFocus: FocusRequester) {
    val colors = FsTheme.colors
    val total = progress?.totalFiles?.takeIf { it > 0 }
    Text(
        text = when {
            progress == null -> stringResource(R.string.disc_checking)
            total == null -> stringResource(R.string.disc_extracting_start)
            else -> stringResource(R.string.disc_extracting, progress.doneFiles, total)
        },
        style = FsTheme.typography.body,
        color = colors.textPrimary,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
    if (progress == null || total == null) {
        LinearProgressIndicator(color = colors.accent, trackColor = colors.surfaceHigh, modifier = Modifier.fillMaxWidth())
    } else {
        LinearProgressIndicator(
            progress = { (progress.doneFiles.toFloat() / total).coerceIn(0f, 1f) },
            color = colors.accent,
            trackColor = colors.surfaceHigh,
            modifier = Modifier.fillMaxWidth(),
        )
    }
    FsButton(
        text = stringResource(R.string.disc_cancel),
        onClick = { onIntent(DiscExtractIntent.Cancel) },
        style = FsButtonStyle.Secondary,
        modifier = Modifier.focusRequester(cancelFocus),
    )
}

/** An extraction takes minutes: the screen stays on so the device doesn't sleep under it. */
@Composable
private fun KeepScreenOn(on: Boolean) {
    val view = LocalView.current
    DisposableEffect(view, on) {
        view.keepScreenOn = on
        onDispose { view.keepScreenOn = false }
    }
}

/** The banner's tone is also a named label, so the outcome never relies on color alone. */
@Composable
private fun DiscOutcomeBanner(outcome: DiscOutcome) {
    val (tone, message) = when (outcome) {
        DiscOutcome.Extracted -> StatusTone.Info to stringResource(R.string.disc_extracted)
        DiscOutcome.Canceled -> StatusTone.Info to stringResource(R.string.disc_canceled)
        is DiscOutcome.Failed -> StatusTone.Error to stringResource(R.string.disc_failed, discProblemText(outcome.problem))
    }
    StatusBanner(tone = tone, message = message, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
}

@Composable
private fun discProblemText(problem: DiscProblem): String = when (problem) {
    DiscProblem.NotADisc -> stringResource(R.string.disc_not_a_disc)
    DiscProblem.OtherGame -> stringResource(R.string.disc_other_game)
    DiscProblem.OtherVersion -> stringResource(R.string.disc_other_version)
    DiscProblem.KeyNeeded -> stringResource(R.string.disc_key_needed)
    DiscProblem.BadKeyFile -> stringResource(R.string.disc_bad_key_file)
    DiscProblem.WrongKey -> stringResource(R.string.disc_wrong_key)
    DiscProblem.CantRead -> stringResource(R.string.disc_cant_read)
    DiscProblem.Failed -> stringResource(R.string.disc_io)
    is DiscProblem.NoSpace -> {
        val needed = problem.neededBytes
        val free = problem.freeBytes
        if (needed == null || free == null) {
            stringResource(R.string.disc_no_space_unknown)
        } else {
            val context = LocalContext.current
            stringResource(
                R.string.disc_no_space,
                Formatter.formatShortFileSize(context, needed),
                Formatter.formatShortFileSize(context, free),
            )
        }
    }
}

/**
 * For the activity's top level, so the pickers' results land whatever shows: opens the image and
 * key file pickers, and once the game files are in calls [onExtracted] (the home screen reads its
 * setup again).
 */
@Composable
fun DiscExtractEffects(disc: DiscExtractViewModel, onExtracted: () -> Unit) {
    val currentOnExtracted by rememberUpdatedState(onExtracted)
    val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) disc.onIntent(DiscExtractIntent.ImagePicked(uri.toString()))
    }
    val keyPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) disc.onIntent(DiscExtractIntent.KeyPicked(uri.toString()))
    }
    LaunchedEffect(disc) {
        disc.effects.collect { effect ->
            when (effect) {
                DiscExtractEffect.OpenImagePicker -> imagePicker.launch(ANY_TYPE)
                DiscExtractEffect.OpenKeyPicker -> keyPicker.launch(ANY_TYPE)
                DiscExtractEffect.Extracted -> currentOnExtracted()
            }
        }
    }
}

private const val PREVIEW_DONE_FILES = 1_284
private const val PREVIEW_TOTAL_FILES = 3_571

@FsPreviews
@Composable
private fun DiscExtractActionPreview() {
    FsTheme {
        DiscExtractAction(
            state = DiscExtractUiState(),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DiscExtractActionKeyPreview() {
    FsTheme {
        DiscExtractAction(
            state = DiscExtractUiState(step = DiscStep.NeedsKey, outcome = DiscOutcome.Failed(DiscProblem.WrongKey)),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun DiscExtractActionExtractingPreview() {
    FsTheme {
        DiscExtractAction(
            state = DiscExtractUiState(step = DiscStep.Extracting(ExtractProgress(PREVIEW_DONE_FILES, PREVIEW_TOTAL_FILES))),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}
