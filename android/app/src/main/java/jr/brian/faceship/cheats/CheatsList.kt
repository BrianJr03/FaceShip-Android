package jr.brian.faceship.cheats

import android.content.ActivityNotFoundException
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.StatusBanner
import jr.brian.faceship.ui.components.StatusTone
import jr.brian.faceship.ui.failureReasonText
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.flow.Flow

private const val TAG = "Cheats"

/** Any file: code lists and game settings files come as .txt or .ini, which pickers label unevenly. */
private val CODE_FILE_TYPES = arrayOf("*/*")

/**
 * The installed game's codes: Import codes and Remove all on top (Import stays in the same place
 * with or without codes, so gamepad focus stays on it after an import), any message, then a row
 * per code. With no game installed it says so and offers no import; with a game library built
 * before cheats, a note says to build the game again (codes can still be imported and set). [importButton] is where the
 * top screen puts focus first. A removed code hands focus to its neighbor, the last one to Import.
 */
@Composable
fun CheatsList(
    state: CheatsUiState,
    onIntent: (CheatsIntent) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(),
    importButton: FocusRequester? = null,
) {
    LaunchedEffect(Unit) { onIntent(CheatsIntent.Refresh) }
    val gameId = state.gameId
    Column(
        modifier = modifier
            .verticalScroll(rememberScrollState())
            .padding(contentPadding),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
    ) {
        when {
            state.loading -> Unit
            gameId == null -> EmptyState(
                title = stringResource(R.string.cheats_no_game_title),
                message = stringResource(R.string.cheats_no_game_message),
                modifier = Modifier.fillMaxWidth(),
            )
            else -> CheatsContent(state = state, gameId = gameId, onIntent = onIntent, importButton = importButton)
        }
    }
}

@Composable
private fun CheatsContent(state: CheatsUiState, gameId: String, onIntent: (CheatsIntent) -> Unit, importButton: FocusRequester?) {
    val importFocus = importButton ?: remember { FocusRequester() }
    val rows = remember { mutableMapOf<String, FocusRequester>() }
    var focusAfterRemove by remember { mutableStateOf<String?>(null) }
    var importAfterRemove by remember { mutableStateOf(false) }
    val names = state.codes.map { it.name }
    LaunchedEffect(names, focusAfterRemove, importAfterRemove) {
        val target = focusAfterRemove?.let { rows[it] }?.takeIf { focusAfterRemove in names }
            ?: importFocus.takeIf { importAfterRemove && names.isEmpty() }
            ?: return@LaunchedEffect
        withFrameNanos { }
        runCatching { target.requestFocus() }
        focusAfterRemove = null
        importAfterRemove = false
    }
    CheatsHeader(
        state = state,
        gameId = gameId,
        onIntent = onIntent,
        importFocus = importFocus,
        onRemovingAll = { importAfterRemove = true },
    )
    if (state.libraryOutdated) {
        StatusBanner(tone = StatusTone.Warning, message = stringResource(R.string.cheats_library_outdated))
    }
    state.message?.let { message ->
        CheatsBanner(message = message, gameId = gameId, onDismiss = { onIntent(CheatsIntent.DismissMessage) })
    }
    if (state.codes.isEmpty()) {
        EmptyState(
            title = stringResource(R.string.cheats_empty_title),
            message = stringResource(R.string.cheats_empty_message, gameId),
            showMark = false,
            modifier = Modifier.fillMaxWidth(),
        )
        return
    }
    FsCard {
        state.codes.forEachIndexed { index, code ->
            CheatRow(
                code = code,
                confirmingRemove = state.confirmRemove == code.name,
                onToggle = { onIntent(CheatsIntent.Toggle(code.name)) },
                onRemove = { focused ->
                    if (focused && state.confirmRemove == code.name) {
                        val neighbor = state.codes.getOrNull(index + 1) ?: state.codes.getOrNull(index - 1)
                        focusAfterRemove = neighbor?.name
                        importAfterRemove = neighbor == null
                    }
                    onIntent(CheatsIntent.Remove(code.name))
                },
                focusRequester = rows.getOrPut(code.name) { FocusRequester() },
            )
        }
    }
}

@Composable
private fun CheatsHeader(
    state: CheatsUiState,
    gameId: String,
    onIntent: (CheatsIntent) -> Unit,
    importFocus: FocusRequester,
    onRemovingAll: () -> Unit,
) {
    val removeAllSource = remember { MutableInteractionSource() }
    val removeAllFocused by removeAllSource.collectIsFocusedAsState()
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        Text(
            text = stringResource(R.string.cheats_game_id, gameId),
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        if (state.codes.isNotEmpty()) {
            Text(
                text = if (state.enabledCount > 0) {
                    pluralStringResource(R.plurals.cheats_on_count, state.enabledCount, state.enabledCount)
                } else {
                    stringResource(R.string.cheats_none_on)
                },
                style = FsTheme.typography.label,
                color = FsTheme.colors.textSecondary,
            )
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
        ) {
            FsButton(
                text = stringResource(if (state.importing) R.string.cheats_importing else R.string.cheats_import),
                onClick = { onIntent(CheatsIntent.PickFile) },
                style = FsButtonStyle.Primary,
                modifier = Modifier.focusRequester(importFocus),
            )
            if (state.codes.isNotEmpty()) {
                FsButton(
                    text = stringResource(if (state.confirmRemoveAll) R.string.cheats_confirm_remove_all else R.string.cheats_remove_all),
                    onClick = {
                        if (state.confirmRemoveAll && removeAllFocused) onRemovingAll()
                        onIntent(CheatsIntent.RemoveAll)
                    },
                    style = FsButtonStyle.Secondary,
                    interactionSource = removeAllSource,
                )
            }
        }
    }
}

@Composable
private fun CheatsBanner(message: CheatsMessage, gameId: String, onDismiss: () -> Unit) {
    val (tone, title, text) = when (message) {
        is CheatsMessage.Imported -> {
            val imported = pluralStringResource(R.plurals.cheats_imported, message.added, message.added)
            if (message.otherGameId != null) {
                Triple(StatusTone.Warning, imported, stringResource(R.string.cheats_other_game, message.otherGameId, gameId))
            } else {
                Triple(StatusTone.Info, null, imported)
            }
        }
        CheatsMessage.ImportEmpty -> Triple(StatusTone.Warning, null, stringResource(R.string.cheats_import_empty))
        is CheatsMessage.ImportFailed ->
            Triple(StatusTone.Error, stringResource(R.string.cheats_import_failed), failureReasonText(message.reason))
        is CheatsMessage.SaveFailed ->
            Triple(StatusTone.Error, stringResource(R.string.cheats_save_failed), failureReasonText(message.reason))
        is CheatsMessage.LoadFailed ->
            Triple(StatusTone.Error, stringResource(R.string.cheats_load_failed), failureReasonText(message.reason))
    }
    StatusBanner(
        tone = tone,
        title = title,
        message = text,
        action = {
            FsButton(text = stringResource(R.string.cheats_dismiss), onClick = onDismiss, style = FsButtonStyle.Secondary)
        },
    )
}

/**
 * Opens the system file picker for each [CheatsEffect.PickFile], whichever screen asked; its
 * answer goes to [onIntent] as [CheatsIntent.Import]. Only the top screen's activity calls this.
 */
@Composable
fun CheatsEffects(effects: Flow<CheatsEffect>, onIntent: (CheatsIntent) -> Unit) {
    val currentOnIntent by rememberUpdatedState(onIntent)
    val picker = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) currentOnIntent(CheatsIntent.Import(uri.toString()))
    }
    LaunchedEffect(effects) {
        effects.collect { effect ->
            when (effect) {
                CheatsEffect.PickFile -> try {
                    picker.launch(CODE_FILE_TYPES)
                } catch (e: ActivityNotFoundException) {
                    Log.w(TAG, "no file picker", e)
                }
            }
        }
    }
}

@FsPreviews
@Composable
private fun CheatsListPreview() {
    FsTheme {
        CheatsList(
            state = CheatsUiState(
                loading = false,
                gameId = PREVIEW_GAME_ID,
                codes = previewCheats(),
                message = CheatsMessage.Imported(added = 4, otherGameId = PREVIEW_OTHER_GAME_ID),
                confirmRemove = previewCheats()[1].name,
            ),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun CheatsListEmptyPreview() {
    FsTheme {
        CheatsList(
            state = CheatsUiState(loading = false, gameId = PREVIEW_GAME_ID),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun CheatsListOutdatedLibraryPreview() {
    FsTheme {
        CheatsList(
            state = CheatsUiState(loading = false, gameId = PREVIEW_GAME_ID, codes = previewCheats(), library = CheatsLibrary.Outdated),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun CheatsListNoGamePreview() {
    FsTheme {
        CheatsList(
            state = CheatsUiState(loading = false),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

internal const val PREVIEW_GAME_ID = "SB4E01"
private const val PREVIEW_OTHER_GAME_ID = "SB4P01"
