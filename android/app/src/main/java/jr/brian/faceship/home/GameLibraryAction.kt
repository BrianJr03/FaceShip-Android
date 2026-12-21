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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.LifecycleResumeEffect
import jr.brian.faceship.R
import jr.brian.faceship.game.ImportProblem
import jr.brian.faceship.game.ImportProgress
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.focus.FocusHandoff
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Any type: file managers label a .so in many ways (or not at all). */
private val LIBRARY_TYPES = arrayOf("*/*")

/**
 * The setup checklist's game library action: how the library is made, then Import (the system
 * file picker), or while a copy runs its progress and Cancel; Remove (pressed twice) when the
 * player has a copy; how the last try ended. A focused button that goes away hands focus to Cancel
 * while copying, else Import.
 */
@Composable
fun GameLibraryAction(state: GameLibraryUiState, onIntent: (GameLibraryIntent) -> Unit, modifier: Modifier = Modifier) {
    val importFocus = remember { FocusRequester() }
    val cancelFocus = remember { FocusRequester() }
    val handoff = remember { FocusHandoff() }
    val layout = listOf(state.importing, state.playerCopy)
    handoff.layout = layout
    LaunchedEffect(layout) {
        withFrameNanos { }
        handoff.settle()
    }
    val target by rememberUpdatedState(if (state.importing) cancelFocus else importFocus)
    LaunchedEffect(handoff.dropped) {
        if (handoff.dropped == 0) return@LaunchedEffect
        withFrameNanos { }
        runCatching { target.requestFocus() }
    }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .onFocusChanged { handoff.onFocusChanged(it.hasFocus) },
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        Text(
            text = stringResource(R.string.library_how_to, state.dropPath),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
        )
        val progress = state.progress
        if (progress != null) {
            CopyProgress(progress = progress, onCancel = { onIntent(GameLibraryIntent.Cancel) }, cancelFocus = cancelFocus)
        } else {
            FsButton(
                text = stringResource(R.string.library_import),
                onClick = { onIntent(GameLibraryIntent.Pick) },
                style = FsButtonStyle.Secondary,
                modifier = Modifier.focusRequester(importFocus),
            )
            if (state.playerCopy) {
                FsButton(
                    text = stringResource(if (state.confirmRemove) R.string.library_confirm_remove else R.string.library_remove),
                    onClick = { onIntent(GameLibraryIntent.Remove) },
                    style = FsButtonStyle.Secondary,
                )
            }
        }
        state.outcome?.let { LibraryOutcomeBanner(it) }
    }
}

@Composable
private fun CopyProgress(progress: ImportProgress, onCancel: () -> Unit, cancelFocus: FocusRequester) {
    val context = LocalContext.current
    val colors = FsTheme.colors
    val copied = Formatter.formatShortFileSize(context, progress.copiedBytes)
    val total = progress.totalBytes?.takeIf { it > 0 }
    Text(
        text = if (total == null) {
            stringResource(R.string.library_copying_unknown, copied)
        } else {
            stringResource(R.string.library_copying, copied, Formatter.formatShortFileSize(context, total))
        },
        style = FsTheme.typography.body,
        color = colors.textPrimary,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
    if (total == null) {
        LinearProgressIndicator(color = colors.accent, trackColor = colors.surfaceHigh, modifier = Modifier.fillMaxWidth())
    } else {
        LinearProgressIndicator(
            progress = { (progress.copiedBytes.toFloat() / total).coerceIn(0f, 1f) },
            color = colors.accent,
            trackColor = colors.surfaceHigh,
            modifier = Modifier.fillMaxWidth(),
        )
    }
    FsButton(
        text = stringResource(R.string.library_cancel),
        onClick = onCancel,
        style = FsButtonStyle.Secondary,
        modifier = Modifier.focusRequester(cancelFocus),
    )
}

/** The banner's tone is also a named label, so the outcome never relies on color alone. */
@Composable
private fun LibraryOutcomeBanner(outcome: LibraryOutcome) {
    val (tone, message) = when (outcome) {
        LibraryOutcome.Imported -> StatusTone.Info to stringResource(R.string.library_imported)
        LibraryOutcome.Removed -> StatusTone.Info to stringResource(R.string.library_removed)
        LibraryOutcome.Canceled -> StatusTone.Info to stringResource(R.string.library_canceled)
        LibraryOutcome.RemoveFailed -> StatusTone.Error to stringResource(R.string.library_remove_failed)
        is LibraryOutcome.ImportFailed ->
            StatusTone.Error to stringResource(R.string.library_failed, stringResource(outcome.problem.detailRes))
    }
    StatusBanner(tone = tone, message = message, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
}

private val ImportProblem.detailRes: Int
    get() = when (this) {
        ImportProblem.CantRead -> R.string.library_cant_read
        ImportProblem.TooLarge -> R.string.library_too_large
        ImportProblem.CantSave -> R.string.library_cant_save
        is ImportProblem.Unusable -> reason.detailRes
    }

/**
 * For the activity's top level, so the picker's result lands whatever shows: looks in the drop
 * folder on every resume, opens the file picker, and after a change calls [onChanged] (the home
 * screen reads the library's status again).
 */
@Composable
fun GameLibraryEffects(library: GameLibraryViewModel, onChanged: () -> Unit) {
    val currentOnChanged by rememberUpdatedState(onChanged)
    LifecycleResumeEffect(library) {
        library.onIntent(GameLibraryIntent.Check)
        onPauseOrDispose { }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) library.onIntent(GameLibraryIntent.Picked(uri.toString()))
    }
    LaunchedEffect(library) {
        library.effects.collect { effect ->
            when (effect) {
                GameLibraryEffect.OpenPicker -> picker.launch(LIBRARY_TYPES)
                GameLibraryEffect.Changed -> currentOnChanged()
            }
        }
    }
}

private const val PREVIEW_TOTAL_BYTES = 73_400_320L
private const val PREVIEW_COPIED_BYTES = 31_457_280L

@FsPreviews
@Composable
private fun GameLibraryActionPreview() {
    FsTheme {
        GameLibraryAction(
            state = GameLibraryUiState(dropPath = stringResource(R.string.preview_library_drop_path), playerCopy = true),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun GameLibraryActionCopyingPreview() {
    FsTheme {
        GameLibraryAction(
            state = GameLibraryUiState(
                dropPath = stringResource(R.string.preview_library_drop_path),
                progress = ImportProgress(PREVIEW_COPIED_BYTES, PREVIEW_TOTAL_BYTES),
            ),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun GameLibraryActionFailedPreview() {
    FsTheme {
        GameLibraryAction(
            state = GameLibraryUiState(
                dropPath = stringResource(R.string.preview_library_drop_path),
                outcome = LibraryOutcome.ImportFailed(ImportProblem.TooLarge),
            ),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}
