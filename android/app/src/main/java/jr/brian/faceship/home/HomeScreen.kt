package jr.brian.faceship.home

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.browse.BrowseEntryRow
import jr.brian.faceship.safemode.SafeModeEffect
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeUiState
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.components.PlayButton
import jr.brian.faceship.ui.focus.bringIntoViewOnFocus
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Zip types as file managers label them; some only say octet-stream. */
private val ZIP_TYPES = arrayOf(
    "application/zip",
    "application/x-zip-compressed",
    "application/x-zip",
    "application/octet-stream",
)

private const val KEY_PLAY = "play"
private const val KEY_SETUP = "setup"
private const val KEY_MESSAGE = "message"
private const val KEY_EMPTY = "empty"
private const val KEY_IMPORT = "import"
private const val KEY_BROWSE = "browse"

/**
 * The home screen's effects, for the activity's top level so they run whichever tab shows: reloads
 * and looks for a crash on every resume (such as back from the game) and whenever [refreshKey]
 * changes, opens the file picker, and sends every Play through [safeMode], which records the launch.
 */
@Composable
fun HomeEffects(
    viewModel: ModsViewModel,
    safeMode: SafeModeViewModel,
    onPlay: (noMods: Boolean) -> Unit,
    refreshKey: Any? = null,
) {
    val currentOnPlay by rememberUpdatedState(onPlay)
    LifecycleResumeEffect(viewModel, refreshKey) {
        viewModel.onIntent(ModsIntent.Refresh)
        safeMode.onIntent(SafeModeIntent.Check)
        onPauseOrDispose { }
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
                ModsEffect.PickZip -> picker.launch(ZIP_TYPES)
            }
        }
    }
}

/** The home screen wired to [viewModel] and [safeMode]; [HomeEffects] must be composed too. */
@Composable
fun HomeRoute(
    viewModel: ModsViewModel,
    safeMode: SafeModeViewModel,
    modifier: Modifier = Modifier,
    onBrowse: () -> Unit = {},
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val safeModeState by safeMode.state.collectAsStateWithLifecycle()
    HomeScreen(
        state = state,
        onIntent = viewModel::onIntent,
        onImport = { viewModel.onIntent(ModsIntent.PickZip) },
        modifier = modifier,
        safeMode = safeModeState,
        onSafeModeIntent = safeMode::onIntent,
        onBrowse = onBrowse,
    )
}

/**
 * Play on top (focused first), the setup banner while the game files are missing, the crash
 * banner after a run that crashed, the current message, then the mods that are on (in load order), those that are off, and Import.
 */
@Composable
fun HomeScreen(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    onImport: () -> Unit,
    modifier: Modifier = Modifier,
    safeMode: SafeModeUiState = SafeModeUiState(),
    onSafeModeIntent: (SafeModeIntent) -> Unit = {},
    onBrowse: () -> Unit = {},
) {
    // Play, or Check again while Play is off: where focus starts and returns.
    val primary = remember { FocusRequester() }
    val listState = rememberLazyListState()
    HomeFocusEffects(state = state, primary = primary, listState = listState)
    SafeModeEffects(safeMode = safeMode, primary = primary, listState = listState, onIntent = onSafeModeIntent)
    NebulaBackground(planet = true, twinkle = true, modifier = modifier.fillMaxSize()) {
        LazyColumn(
            state = listState,
            contentPadding = screenPadding(),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier.fillMaxSize(),
        ) {
            item(key = KEY_PLAY) {
                PlayButton(
                    onPlay = { onIntent(ModsIntent.Play) },
                    enabled = state.gameFilesPresent,
                    modifier = Modifier
                        .padding(vertical = FsTheme.spacing.lg)
                        .selectOnFocus(null, onIntent)
                        .then(if (state.gameFilesPresent) Modifier.focusRequester(primary) else Modifier),
                )
            }
            if (!state.gameFilesPresent) {
                item(key = KEY_SETUP) {
                    SetupBanner(
                        onCheckAgain = { onIntent(ModsIntent.Refresh) },
                        checkAgainModifier = Modifier.focusRequester(primary),
                        modifier = Modifier.selectOnFocus(null, onIntent),
                    )
                }
            }
            crashBannerItem(
                safeMode = safeMode,
                mods = state.mods,
                canPlay = state.canPlay,
                onIntent = onSafeModeIntent,
                onModsIntent = onIntent,
            )
            state.message?.let { message ->
                item(key = KEY_MESSAGE) {
                    MessageBanner(message = message, onIntent = onIntent, modifier = Modifier.selectOnFocus(null, onIntent))
                }
            }
            if (!state.loading) {
                modSections(state = state, onIntent = onIntent, onImport = onImport)
                item(key = KEY_BROWSE) {
                    BrowseEntryRow(onBrowse = onBrowse, modifier = Modifier.selectOnFocus(null, onIntent))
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
private fun HomeFocusEffects(state: ModsUiState, primary: FocusRequester, listState: LazyListState) {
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
                primary.requestFocus()
            }
        }
    }
}

private fun LazyListScope.modSections(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    onImport: () -> Unit,
) {
    if (state.mods.isEmpty()) {
        item(key = KEY_EMPTY) {
            EmptyMods(
                importing = state.importing,
                onImport = onImport,
                modifier = Modifier.selectOnFocus(null, onIntent),
            )
        }
        return
    }
    // One items() call for headers and mods alike: a mod that changes section keeps its
    // composition, and so its focus, instead of being rebuilt by another block's content.
    items(homeRows(state.mods), key = { it.key }, contentType = { it.contentType }) { row ->
        when (row) {
            is HomeRow.Header -> ModSectionHeader(
                title = stringResource(if (row.on) R.string.mods_on_title else R.string.mods_off_title),
                hint = if (row.on) stringResource(R.string.mods_on_hint) else null,
                modifier = Modifier.fillMaxWidth(),
            )
            is HomeRow.Mod -> ModRow(
                mod = row.mod,
                onIntent = onIntent,
                modifier = Modifier.selectOnFocus(row.mod.name, onIntent),
            )
        }
    }
    item(key = KEY_IMPORT) {
        ImportRow(
            importing = state.importing,
            onImport = onImport,
            modifier = Modifier
                .padding(top = FsTheme.spacing.lg)
                .selectOnFocus(null, onIntent),
        )
    }
}

@Composable
private fun EmptyMods(importing: Boolean, onImport: () -> Unit, modifier: Modifier = Modifier) {
    EmptyState(
        title = stringResource(R.string.mods_empty_title),
        message = stringResource(R.string.mods_empty_message, modsFolder()),
        modifier = modifier,
        action = {
            FsButton(
                text = stringResource(if (importing) R.string.mods_importing else R.string.mods_import),
                onClick = { if (!importing) onImport() },
                modifier = Modifier.bringIntoViewOnFocus(),
            )
        },
    )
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

@FsPreviews
@Composable
private fun HomeScreenModsPreview() {
    FsTheme {
        HomeScreen(
            state = ModsUiState(
                loading = false,
                mods = listOf(
                    ModItem(stringResource(R.string.preview_mod_name), enabled = true, position = 1, canMoveDown = true),
                    ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2, canMoveUp = true),
                    ModItem(stringResource(R.string.preview_mod_name_3), enabled = false),
                ),
            ),
            onIntent = {},
            onImport = {},
        )
    }
}

@FsPreviews
@Composable
private fun HomeScreenSetupPreview() {
    FsTheme {
        HomeScreen(
            state = ModsUiState(loading = false, gameFilesPresent = false),
            onIntent = {},
            onImport = {},
        )
    }
}
