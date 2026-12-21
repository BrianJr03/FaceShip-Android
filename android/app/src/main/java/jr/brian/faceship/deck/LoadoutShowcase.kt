package jr.brian.faceship.deck

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.browse.BrowseEntryRow
import jr.brian.faceship.home.ImportRow
import jr.brian.faceship.home.MessageBanner
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.home.PREVIEW_REPORT
import jr.brian.faceship.home.SetupChecklist
import jr.brian.faceship.home.modsFolder
import jr.brian.faceship.home.previewSetup
import jr.brian.faceship.safemode.LastCrash
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeUiState
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.safemode.crashSuggestion
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val KEY_HERO = "hero"
private const val KEY_MESSAGE = "message"
private const val KEY_FILMSTRIP = "filmstrip"
private const val KEY_HINT = "hint"
private const val KEY_IMPORT = "import"
private const val KEY_BROWSE = "browse"

/** The top screen's Loadout wired to [mods] and [safeMode]; HomeEffects must be composed too. */
@Composable
fun LoadoutShowcaseRoute(
    mods: ModsViewModel,
    safeMode: SafeModeViewModel,
    deckShowing: Boolean,
    onBrowse: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by mods.state.collectAsStateWithLifecycle()
    val safeModeState by safeMode.state.collectAsStateWithLifecycle()
    LoadoutShowcase(
        state = state,
        onIntent = mods::onIntent,
        deckShowing = deckShowing,
        onBrowse = onBrowse,
        modifier = modifier,
        safeMode = safeModeState,
        onSafeModeIntent = safeMode::onIntent,
    )
}

/**
 * The showcased mod with Play (focused first) and Turn on/Turn off, or the [CrashCard] in its
 * place while the last run's crash is not dealt with, or the [SetupChecklist] while the game files
 * are missing; the message banner, then the filmstrip of your mods and the button hints. X toggles the showcased mod and
 * Y picks it up to reorder ([LoadoutKeys]). With no deck ([deckShowing] false, one screen) Import
 * and Discover stay here as rows, since nothing else reaches them.
 */
@Composable
fun LoadoutShowcase(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    deckShowing: Boolean,
    onBrowse: () -> Unit,
    modifier: Modifier = Modifier,
    safeMode: SafeModeUiState = SafeModeUiState(),
    onSafeModeIntent: (SafeModeIntent) -> Unit = {},
) {
    // Play, or Check again while Play is off: where focus starts and returns.
    val primary = remember { FocusRequester() }
    val listState = rememberLazyListState()
    val currentState by rememberUpdatedState(state)
    val currentOnIntent by rememberUpdatedState(onIntent)
    LoadoutFocusEffects(state = state, primary = primary, listState = listState)
    CrashCardEffects(safeMode = safeMode, primary = primary, listState = listState, onIntent = onSafeModeIntent)
    DisposableEffect(Unit) {
        onDispose { currentOnIntent(ModsIntent.CancelCarry) }
    }
    NebulaBackground(planet = true, modifier = modifier.fillMaxSize()) {
        LazyColumn(
            state = listState,
            contentPadding = screenPadding(),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier
                .fillMaxSize()
                .onPreviewKeyEvent { event ->
                    val native = event.nativeKeyEvent
                    val result = LoadoutKeys.resolve(
                        keyCode = native.keyCode,
                        down = event.type == KeyEventType.KeyDown,
                        repeatCount = native.repeatCount,
                        state = currentState,
                    )
                    when (result) {
                        LoadoutKeyResult.Pass -> false
                        LoadoutKeyResult.Swallow -> true
                        is LoadoutKeyResult.Send -> {
                            currentOnIntent(result.intent)
                            true
                        }
                    }
                },
        ) {
            item(key = KEY_HERO) {
                val crash = safeMode.crash
                if (!state.loading && !state.gameFilesPresent) {
                    SetupChecklist(
                        setup = state.setup,
                        onCheckAgain = { onIntent(ModsIntent.Refresh) },
                        checkAgainModifier = Modifier.focusRequester(primary),
                    )
                } else if (crash != null) {
                    CrashCard(
                        suggestion = crashSuggestion(
                            lastEnabledMod = safeMode.lastEnabledMod,
                            mods = state.mods,
                            canPlay = state.canPlay,
                            hasReport = crash.reportName != null,
                        ),
                        onIntent = onSafeModeIntent,
                        reportOpen = safeMode.report != null,
                    )
                } else {
                    ModShowcaseHero(
                        state = state,
                        onIntent = onIntent,
                        playFocus = primary,
                        emptyMessage = if (state.loading) "" else stringResource(R.string.mods_empty_message, modsFolder()),
                    )
                }
            }
            state.message?.let { message ->
                item(key = KEY_MESSAGE) {
                    MessageBanner(message = message, onIntent = onIntent)
                }
            }
            if (state.mods.isNotEmpty()) {
                item(key = KEY_FILMSTRIP) {
                    Filmstrip(
                        mods = state.mods,
                        selected = state.showcased?.name,
                        carrying = state.carrying,
                        onIntent = onIntent,
                    )
                }
                item(key = KEY_HINT) {
                    Text(
                        text = stringResource(if (deckShowing) R.string.loadout_hint_dual else R.string.loadout_hint_single),
                        style = FsTheme.typography.label,
                        color = FsTheme.colors.textSecondary,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            if (!deckShowing && !state.loading) {
                item(key = KEY_IMPORT) {
                    ImportRow(
                        importing = state.importing,
                        onImport = { onIntent(ModsIntent.PickZip) },
                        modifier = Modifier.padding(top = FsTheme.spacing.lg),
                    )
                }
                item(key = KEY_BROWSE) {
                    BrowseEntryRow(onBrowse = onBrowse)
                }
            }
        }
    }
}

/**
 * Focus starts on [primary] and moves there again when Play turns on or off; a new message scrolls
 * the top into view (its banner takes focus itself), and focus goes back to [primary] once it is
 * dealt with.
 */
@Composable
private fun LoadoutFocusEffects(state: ModsUiState, primary: FocusRequester, listState: LazyListState) {
    val reducedMotion = FsTheme.motion.reduced
    LaunchedEffect(state.gameFilesPresent) {
        // Play is a list item, composed at the first layout after this effect starts.
        withFrameNanos { }
        runCatching { primary.requestFocus() }
    }
    var messageShown by remember { mutableStateOf(false) }
    LaunchedEffect(state.message) {
        when {
            state.message != null -> {
                messageShown = true
                if (reducedMotion) listState.scrollToItem(0) else listState.animateScrollToItem(0)
            }
            messageShown -> {
                messageShown = false
                runCatching { primary.requestFocus() }
            }
        }
    }
}

/** The safe drawing insets plus the screen margin, so the list scrolls under the system bars. */
@Composable
private fun screenPadding(): PaddingValues {
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val direction = LocalLayoutDirection.current
    val margin = FsTheme.spacing.xl
    return PaddingValues(
        start = insets.calculateStartPadding(direction) + margin,
        top = insets.calculateTopPadding() + margin,
        end = insets.calculateEndPadding(direction) + margin,
        bottom = insets.calculateBottomPadding() + margin,
    )
}

@Composable
private fun previewLoadout(carrying: Boolean = false): ModsUiState {
    val name = stringResource(R.string.preview_mod_name)
    return ModsUiState(
        loading = false,
        mods = listOf(
            ModItem(name, enabled = true, position = 1, xmls = listOf(stringResource(R.string.preview_mod_xml))),
            ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2),
            ModItem(stringResource(R.string.preview_mod_name_3), enabled = false),
        ),
        selectedMod = name,
        carrying = if (carrying) name else null,
    )
}

@FsPreviews
@Composable
private fun LoadoutShowcasePreview() {
    FsTheme {
        LoadoutShowcase(state = previewLoadout(), onIntent = {}, deckShowing = true, onBrowse = {})
    }
}

@FsPreviews
@Composable
private fun LoadoutShowcaseCarryingSingleScreenPreview() {
    FsTheme {
        LoadoutShowcase(state = previewLoadout(carrying = true), onIntent = {}, deckShowing = false, onBrowse = {})
    }
}

@FsPreviews
@Composable
private fun LoadoutShowcaseSetupPreview() {
    FsTheme {
        LoadoutShowcase(
            state = ModsUiState(loading = false, setup = previewSetup()),
            onIntent = {},
            deckShowing = true,
            onBrowse = {},
        )
    }
}

@FsPreviews
@Composable
private fun LoadoutShowcaseCrashPreview() {
    FsTheme {
        LoadoutShowcase(
            state = previewLoadout(),
            onIntent = {},
            deckShowing = true,
            onBrowse = {},
            safeMode = SafeModeUiState(
                crash = LastCrash(reportName = PREVIEW_REPORT, atMillis = 0L),
                lastEnabledMod = stringResource(R.string.preview_mod_name_2),
            ),
        )
    }
}
