package jr.brian.faceship.home

import android.content.Context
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.LifecycleResumeEffect
import jr.brian.faceship.R
import jr.brian.faceship.game.BundleImported
import jr.brian.faceship.game.BundlePhase
import jr.brian.faceship.game.BundleProblem
import jr.brian.faceship.game.BundleProgress
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.focus.FocusHandoff
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Zip only; some file managers label it application/x-zip-compressed or octet-stream. */
private val BUNDLE_TYPES = arrayOf("application/zip", "application/x-zip-compressed", "application/octet-stream")

/**
 * The setup checklist's main action: Import game bundle (the file picker), how a bundle is made,
 * then while it runs the phase, file and byte counts and Cancel, and how the last try ended.
 * [primaryModifier] (where focus starts on the home screen) goes on Import, or Cancel while that
 * shows. A focused button that goes away hands focus to the next one that appears.
 */
@Composable
fun GameBundleAction(
    state: GameBundleUiState,
    onIntent: (GameBundleIntent) -> Unit,
    modifier: Modifier = Modifier,
    primaryModifier: Modifier = Modifier,
) {
    val importFocus = remember { FocusRequester() }
    val cancelFocus = remember { FocusRequester() }
    val handoff = remember { FocusHandoff() }
    val showCancel = state.cancelable && !state.canceling
    val layout = listOf(state.busy, showCancel)
    handoff.layout = layout
    var focusPending by remember { mutableStateOf(false) }
    LaunchedEffect(layout) {
        withFrameNanos { }
        handoff.settle()
    }
    LaunchedEffect(handoff.dropped) {
        if (handoff.dropped > 0) focusPending = true
    }
    // Finishing has no button: the request waits for Import or Cancel to come back.
    val target by rememberUpdatedState(if (showCancel) cancelFocus else importFocus.takeIf { !state.busy })
    LaunchedEffect(focusPending, layout) {
        val requester = target ?: return@LaunchedEffect
        if (!focusPending) return@LaunchedEffect
        withFrameNanos { }
        runCatching { requester.requestFocus() }
        focusPending = false
    }
    Column(
        modifier = modifier
            .fillMaxWidth()
            .onFocusChanged { handoff.onFocusChanged(it.hasFocus) },
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        val progress = state.progress
        if (progress == null) {
            FsButton(
                text = stringResource(R.string.bundle_import),
                onClick = { onIntent(GameBundleIntent.Pick) },
                style = FsButtonStyle.Primary,
                modifier = primaryModifier.focusRequester(importFocus),
            )
        }
        Text(
            text = stringResource(R.string.bundle_how_to, state.dropFolder),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
        )
        if (progress != null) {
            BundleProgressView(progress = progress, canceling = state.canceling)
            if (showCancel) {
                FsButton(
                    text = stringResource(R.string.bundle_cancel),
                    onClick = { onIntent(GameBundleIntent.Cancel) },
                    style = FsButtonStyle.Secondary,
                    modifier = primaryModifier.focusRequester(cancelFocus),
                )
            }
        }
        state.outcome?.let { BundleOutcomeBanner(it) }
    }
}

@Composable
private fun BundleProgressView(progress: BundleProgress, canceling: Boolean) {
    val context = LocalContext.current
    val colors = FsTheme.colors
    val text = when {
        canceling -> stringResource(R.string.bundle_canceling)
        progress.phase == BundlePhase.Checking -> stringResource(R.string.bundle_checking)
        progress.phase == BundlePhase.Finishing -> stringResource(R.string.bundle_finishing)
        progress.phase == BundlePhase.CleaningUp -> stringResource(R.string.bundle_cleaning_up)
        else -> pluralStringResource(
            R.plurals.bundle_unpacking,
            progress.totalFiles,
            progress.files,
            progress.totalFiles,
            Formatter.formatShortFileSize(context, progress.bytes),
            Formatter.formatShortFileSize(context, progress.totalBytes),
        )
    }
    Text(
        text = text,
        style = FsTheme.typography.body,
        color = colors.textPrimary,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
    if (progress.phase == BundlePhase.Unpacking && !canceling && progress.totalBytes > 0) {
        LinearProgressIndicator(
            progress = { (progress.bytes.toFloat() / progress.totalBytes).coerceIn(0f, 1f) },
            color = colors.accent,
            trackColor = colors.surfaceHigh,
            modifier = Modifier.fillMaxWidth(),
        )
    } else {
        LinearProgressIndicator(color = colors.accent, trackColor = colors.surfaceHigh, modifier = Modifier.fillMaxWidth())
    }
}

/** The banner's tone is also a named label, so the outcome never relies on color alone. */
@Composable
private fun BundleOutcomeBanner(outcome: BundleOutcome) {
    val context = LocalContext.current
    val (tone, message) = when (outcome) {
        is BundleOutcome.Imported -> StatusTone.Info to importedText(outcome.imported)
        BundleOutcome.Canceled -> StatusTone.Info to stringResource(R.string.bundle_canceled)
        BundleOutcome.StillCopying -> StatusTone.Info to stringResource(R.string.bundle_still_copying)
        BundleOutcome.Resumed -> StatusTone.Info to stringResource(R.string.bundle_resumed)
        BundleOutcome.CleanedUp -> StatusTone.Warning to stringResource(R.string.bundle_cleaned_up)
        is BundleOutcome.Failed ->
            StatusTone.Error to stringResource(R.string.bundle_failed, problemText(context, outcome.problem))
    }
    StatusBanner(tone = tone, message = message, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
}

@Composable
private fun importedText(imported: BundleImported): String {
    val size = Formatter.formatShortFileSize(LocalContext.current, imported.bytes)
    val files = pluralStringResource(R.plurals.bundle_home_imported, imported.files, imported.files, size)
    return if (imported.hdPack) stringResource(R.string.bundle_home_imported_hd, files) else files
}

@Composable
private fun problemText(context: Context, problem: BundleProblem): String = when (problem) {
    BundleProblem.CantRead -> stringResource(R.string.bundle_cant_read)
    BundleProblem.NotAZip -> stringResource(R.string.bundle_not_a_zip)
    BundleProblem.Unsupported -> stringResource(R.string.bundle_unsupported)
    BundleProblem.NoManifest -> stringResource(R.string.bundle_no_manifest)
    BundleProblem.BadManifest -> stringResource(R.string.bundle_bad_manifest)
    is BundleProblem.NewerFormat -> stringResource(R.string.bundle_newer_format)
    is BundleProblem.ContractMismatch -> stringResource(
        if (problem.bundle > problem.app) R.string.bundle_contract_newer else R.string.bundle_contract_older,
    )
    BundleProblem.NoGameFiles -> stringResource(R.string.bundle_no_game_files)
    BundleProblem.NoHdManifest -> stringResource(R.string.bundle_no_hd_manifest)
    BundleProblem.NoLibrary -> stringResource(R.string.bundle_no_library)
    BundleProblem.UnsafePath -> stringResource(R.string.bundle_unsafe_path)
    BundleProblem.TooLarge -> stringResource(R.string.bundle_too_large)
    is BundleProblem.NoSpace -> stringResource(
        R.string.bundle_no_space,
        Formatter.formatShortFileSize(context, problem.neededBytes),
        Formatter.formatShortFileSize(context, problem.freeBytes),
    )
    BundleProblem.LibraryChecksum -> stringResource(R.string.bundle_library_checksum)
    is BundleProblem.LibraryUnusable -> stringResource(problem.reason.detailRes)
    BundleProblem.Damaged -> stringResource(R.string.bundle_damaged)
    BundleProblem.CantSave -> stringResource(R.string.library_cant_save)
}

/**
 * For the activity's top level, so the picker's result lands whatever shows: looks in the drop
 * folder on every resume, opens the file picker, and after a change calls [onChanged] with what
 * was imported (null when only an interrupted import was finished).
 */
@Composable
fun GameBundleEffects(bundle: GameBundleViewModel, onChanged: (BundleImported?) -> Unit) {
    val currentOnChanged by rememberUpdatedState(onChanged)
    LifecycleResumeEffect(bundle) {
        bundle.onIntent(GameBundleIntent.Check)
        onPauseOrDispose { }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) bundle.onIntent(GameBundleIntent.Picked(uri.toString()))
    }
    LaunchedEffect(bundle) {
        bundle.effects.collect { effect ->
            when (effect) {
                GameBundleEffect.OpenPicker -> picker.launch(BUNDLE_TYPES)
                is GameBundleEffect.Changed -> currentOnChanged(effect.imported)
            }
        }
    }
}

private const val PREVIEW_FILES = 1_204
private const val PREVIEW_DONE_FILES = 518
private const val PREVIEW_TOTAL_BYTES = 3_221_225_472L
private const val PREVIEW_DONE_BYTES = 1_288_490_189L

@Composable
private fun BundleActionPreview(state: GameBundleUiState) {
    FsTheme {
        GameBundleAction(
            state = state.copy(dropFolder = stringResource(R.string.preview_bundle_drop_folder)),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun GameBundleActionPreview() {
    BundleActionPreview(GameBundleUiState())
}

@FsPreviews
@Composable
private fun GameBundleActionUnpackingPreview() {
    BundleActionPreview(
        GameBundleUiState(
            progress = BundleProgress(BundlePhase.Unpacking, PREVIEW_DONE_FILES, PREVIEW_FILES, PREVIEW_DONE_BYTES, PREVIEW_TOTAL_BYTES),
        ),
    )
}

@FsPreviews
@Composable
private fun GameBundleActionFailedPreview() {
    BundleActionPreview(
        GameBundleUiState(outcome = BundleOutcome.Failed(BundleProblem.NoSpace(PREVIEW_TOTAL_BYTES, PREVIEW_DONE_BYTES))),
    )
}

@FsPreviews
@Composable
private fun SetupChecklistBundlePreview() {
    FsTheme {
        val drop = stringResource(R.string.preview_bundle_drop_folder)
        SetupChecklist(
            setup = previewSetup(),
            onCheckAgain = {},
            modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl),
            bundleAction = { primary ->
                GameBundleAction(state = GameBundleUiState(dropFolder = drop), onIntent = {}, primaryModifier = primary)
            },
        )
    }
}
