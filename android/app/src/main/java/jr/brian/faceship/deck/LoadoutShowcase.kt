package jr.brian.faceship.deck

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.home.DiscExtractAction
import jr.brian.faceship.home.DiscExtractViewModel
import jr.brian.faceship.home.GalaxyTryItBanner
import jr.brian.faceship.home.GameBundleAction
import jr.brian.faceship.home.GameBundleIntent
import jr.brian.faceship.home.GameBundleViewModel
import jr.brian.faceship.home.GameLibraryAction
import jr.brian.faceship.home.GameLibraryIntent
import jr.brian.faceship.home.GameLibraryViewModel
import jr.brian.faceship.home.MessageBanner
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModSectionHeader
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.home.PREVIEW_REPORT
import jr.brian.faceship.home.SetupChecklist
import jr.brian.faceship.home.previewSetup
import jr.brian.faceship.safemode.LastCrash
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeUiState
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.safemode.crashSuggestion
import jr.brian.faceship.settings.SettingsIntent
import jr.brian.faceship.settings.SettingsViewModel
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.focus.FocusRoom
import jr.brian.faceship.ui.focus.FocusTop
import jr.brian.faceship.ui.focus.LocalFocusRoom
import jr.brian.faceship.ui.focus.clipBelowStatusBar
import jr.brian.faceship.ui.focus.focusTop
import jr.brian.faceship.ui.focus.fsScreenPadding
import jr.brian.faceship.ui.theme.FsBesideRailPreviews
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val KEY_HERO = "hero"
private const val KEY_MODS_TITLE = "mods-title"
private const val KEY_MESSAGE = "message"
private const val KEY_GALAXY = "galaxy"
private const val KEY_FILMSTRIP = "filmstrip"
private const val KEY_HINT = "hint"
private const val KEY_DETAILS = "details"

/**
 * The top screen's Loadout wired to [mods], [safeMode], [settings] (the Galaxy banner shows
 * once setup is complete), [library] (the checklist's library import), [disc] (its disc image
 * extraction) and [bundle] (its game bundle import); HomeEffects, GameLibraryEffects,
 * DiscExtractEffects and GameBundleEffects must be composed too. [onMods] opens Discover.
 */
@Composable
fun LoadoutShowcaseRoute(
    mods: ModsViewModel,
    safeMode: SafeModeViewModel,
    settings: SettingsViewModel,
    deckShowing: Boolean,
    library: GameLibraryViewModel,
    disc: DiscExtractViewModel,
    bundle: GameBundleViewModel,
    onMods: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by mods.state.collectAsStateWithLifecycle()
    val libraryState by library.state.collectAsStateWithLifecycle()
    val discState by disc.state.collectAsStateWithLifecycle()
    val bundleState by bundle.state.collectAsStateWithLifecycle()
    val safeModeState by safeMode.state.collectAsStateWithLifecycle()
    val settingsState by settings.state.collectAsStateWithLifecycle()
    LoadoutShowcase(
        state = state,
        onIntent = mods::onIntent,
        deckShowing = deckShowing,
        onMods = onMods,
        modifier = modifier,
        safeMode = safeModeState,
        onSafeModeIntent = safeMode::onIntent,
        galaxyBanner = !state.loading && state.setup.complete && settingsState.offersGalaxy,
        onGalaxyIntent = settings::onIntent,
        onCheckAgain = {
            library.onIntent(GameLibraryIntent.Check)
            bundle.onIntent(GameBundleIntent.Check)
        },
        libraryAction = { GameLibraryAction(state = libraryState, onIntent = library::onIntent) },
        gameFilesAction = { DiscExtractAction(state = discState, onIntent = disc::onIntent) },
        bundleAction = { primaryModifier ->
            GameBundleAction(state = bundleState, onIntent = bundle::onIntent, primaryModifier = primaryModifier)
        },
    )
}

/**
 * The [LoadoutGameCard] (the base game, with Play focused first and Mods, which opens Discover
 * through [onMods]), or the [CrashCard] in its place while the last run's crash is not dealt with,
 * or the [SetupChecklist] while the game files or game library are missing; the message banner,
 * then the Mods section ([modsSection]): the filmstrip of your mods and the button hints, or a
 * line that leads to Mods. Focusing a tile never changes the card: the focused mod's details are
 * on the bottom deck, or ([deckShowing] false) in a line under the filmstrip. A and X toggle the
 * focused mod and Y picks it up to reorder ([LoadoutKeys]); while it is carried, the hint line
 * says how to place it.
 * [galaxyBanner] offers the Galaxy theme under the message, through [onGalaxyIntent]. Check again
 * also calls [onCheckAgain]; [libraryAction] goes under the checklist's game library item and
 * [gameFilesAction] under its game files item, and [bundleAction] (Import game bundle, which then
 * takes first focus) at the checklist's top.
 */
@Composable
fun LoadoutShowcase(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    deckShowing: Boolean,
    onMods: () -> Unit,
    modifier: Modifier = Modifier,
    safeMode: SafeModeUiState = SafeModeUiState(),
    onSafeModeIntent: (SafeModeIntent) -> Unit = {},
    galaxyBanner: Boolean = false,
    onGalaxyIntent: (SettingsIntent) -> Unit = {},
    onCheckAgain: () -> Unit = {},
    libraryAction: (@Composable () -> Unit)? = null,
    gameFilesAction: (@Composable () -> Unit)? = null,
    bundleAction: (@Composable (primaryModifier: Modifier) -> Unit)? = null,
) {
    // Play, or Check again while Play is off: where focus starts and returns.
    val primary = remember { FocusRequester() }
    GalaxyBannerFocus(shown = galaxyBanner, primary = primary)
    val listState = rememberLazyListState()
    val currentState by rememberUpdatedState(state)
    val currentOnIntent by rememberUpdatedState(onIntent)
    LoadoutFocusEffects(state = state, primary = primary, listState = listState)
    CrashCardEffects(safeMode = safeMode, primary = primary, listState = listState, onIntent = onSafeModeIntent)
    DisposableEffect(Unit) {
        onDispose { currentOnIntent(ModsIntent.CancelCarry) }
    }
    // The details and hint line under the filmstrip, so a focused tile scrolls them into view too.
    var belowHeight by remember { mutableIntStateOf(0) }
    val gap = FsTheme.spacing.lg
    val filmstripRoom = FocusRoom(below = with(LocalDensity.current) { belowHeight.toDp() } + gap)
    // Up from the filmstrip lands on a card button: scroll back to the top so the card shows whole.
    val heroTop = remember(listState) { FocusTop { listState.layoutInfo.viewportSize.height } }
    val crash = safeMode.crash
    val section = modsSection(state, cardShown = !state.setupNeeded && crash == null)
    val details = belowRowDetails(state, deckShowing)
    NebulaBackground(planet = true, modifier = modifier.fillMaxSize()) {
        LazyColumn(
            state = listState,
            contentPadding = fsScreenPadding(),
            verticalArrangement = Arrangement.spacedBy(gap),
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier
                .fillMaxSize()
                .clipBelowStatusBar()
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
                HeroItem(top = heroTop) {
                    if (state.setupNeeded) {
                        SetupChecklist(
                            setup = state.setup,
                            onCheckAgain = {
                                onIntent(ModsIntent.Refresh)
                                onCheckAgain()
                            },
                            checkAgainModifier = Modifier.focusRequester(primary),
                            libraryAction = libraryAction,
                            gameFilesAction = gameFilesAction,
                            bundleAction = bundleAction,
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
                        LoadoutGameCard(state = state, onIntent = onIntent, onMods = onMods, playFocus = primary)
                    }
                }
            }
            state.message?.let { message ->
                item(key = KEY_MESSAGE) {
                    MessageBanner(message = message, onIntent = onIntent)
                }
            }
            if (galaxyBanner) {
                item(key = KEY_GALAXY) {
                    GalaxyTryItBanner(
                        onTry = { onGalaxyIntent(SettingsIntent.TryGalaxy) },
                        onDismiss = { onGalaxyIntent(SettingsIntent.DismissGalaxyBanner) },
                    )
                }
            }
            if (section != ModsSection.Hidden) {
                item(key = KEY_MODS_TITLE) {
                    ModSectionHeader(
                        title = stringResource(R.string.loadout_mods_title),
                        hint = if (section == ModsSection.Empty) stringResource(R.string.loadout_mods_empty) else null,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            if (section == ModsSection.Row) {
                item(key = KEY_FILMSTRIP) {
                    CompositionLocalProvider(LocalFocusRoom provides filmstripRoom) {
                        Filmstrip(
                            mods = state.mods,
                            selected = state.showcased?.name,
                            carrying = state.carrying,
                            onIntent = onIntent,
                        )
                    }
                }
                item(key = KEY_HINT) {
                    Column(
                        verticalArrangement = Arrangement.spacedBy(gap),
                        modifier = Modifier.fillMaxWidth().onSizeChanged { belowHeight = it.height },
                    ) {
                        details?.let { ModDetailsLine(mod = it, onCount = state.enabledCount) }
                        LoadoutHint(carrying = state.carrying, deckShowing = deckShowing)
                    }
                }
            }
        }
    }
}

/** The button hints, or how to place the [carrying] mod while one is picked up. */
@Composable
private fun LoadoutHint(carrying: String?, deckShowing: Boolean, modifier: Modifier = Modifier) {
    Text(
        text = when {
            carrying != null -> stringResource(R.string.loadout_carrying, carrying)
            deckShowing -> stringResource(R.string.loadout_hint_dual)
            LocalDeckBelow.current -> stringResource(R.string.loadout_hint_stacked)
            else -> stringResource(R.string.loadout_hint_single)
        },
        style = FsTheme.typography.label,
        color = if (carrying != null) FsTheme.colors.accent else FsTheme.colors.textSecondary,
        modifier = modifier.fillMaxWidth(),
    )
}

/** The hero slot: its controls bring all of it into view with them ([FocusTop]). */
@Composable
private fun HeroItem(top: FocusTop, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalFocusRoom provides FocusRoom(toTopOf = top)) {
        Box(modifier = modifier.focusTop(top)) { content() }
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
    // Keyed on loading too: with setup incomplete, Check again only appears once the first load ends.
    // setupAsked: a Play that opened the checklist brings focus back to it.
    LaunchedEffect(state.loading, state.setup.complete, state.setupAsked) {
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

/** Its buttons take the banner away with them, so focus goes back to [primary] once it's gone. */
@Composable
private fun GalaxyBannerFocus(shown: Boolean, primary: FocusRequester) {
    var wasShown by remember { mutableStateOf(shown) }
    LaunchedEffect(shown) {
        if (wasShown && !shown) {
            withFrameNanos { }
            runCatching { primary.requestFocus() }
        }
        wasShown = shown
    }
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
        LoadoutShowcase(state = previewLoadout(), onIntent = {}, deckShowing = true, onMods = {}, galaxyBanner = true)
    }
}

@FsBesideRailPreviews
@Composable
private fun LoadoutShowcaseBesideRailPreview() {
    FsTheme {
        LoadoutShowcase(state = previewLoadout(), onIntent = {}, deckShowing = false, onMods = {})
    }
}

@FsPreviews
@Composable
private fun LoadoutShowcaseCarryingSingleScreenPreview() {
    FsTheme {
        LoadoutShowcase(state = previewLoadout(carrying = true), onIntent = {}, deckShowing = false, onMods = {})
    }
}

@FsPreviews
@Composable
private fun LoadoutShowcaseNoModsPreview() {
    FsTheme {
        LoadoutShowcase(state = ModsUiState(loading = false), onIntent = {}, deckShowing = true, onMods = {})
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
            onMods = {},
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
            onMods = {},
            safeMode = SafeModeUiState(
                crash = LastCrash(reportName = PREVIEW_REPORT, atMillis = 0L),
                lastEnabledMod = stringResource(R.string.preview_mod_name_2),
            ),
        )
    }
}
