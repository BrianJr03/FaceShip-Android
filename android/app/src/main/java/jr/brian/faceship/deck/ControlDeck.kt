package jr.brian.faceship.deck

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.browse.BrowseStatus
import jr.brian.faceship.browse.BrowseUiState
import jr.brian.faceship.browse.DiscoverDeck
import jr.brian.faceship.browse.ModDetailsUiState
import jr.brian.faceship.cheats.CheatsIntent
import jr.brian.faceship.cheats.CheatsList
import jr.brian.faceship.cheats.CheatsUiState
import jr.brian.faceship.cheats.CheatsViewModel
import jr.brian.faceship.dual.TouchActionButton
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.loadouts.LoadoutEditor
import jr.brian.faceship.loadouts.LoadoutsEffect
import jr.brian.faceship.loadouts.LoadoutsIntent
import jr.brian.faceship.loadouts.LoadoutsUiState
import jr.brian.faceship.loadouts.LoadoutsViewModel
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.safemode.suspectMod
import jr.brian.faceship.settings.SettingsIntent
import jr.brian.faceship.settings.SettingsList
import jr.brian.faceship.settings.SettingsUiState
import jr.brian.faceship.settings.SettingsViewModel
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.focus.focusEdgeRoom
import jr.brian.faceship.ui.system.fsSafeDrawing
import jr.brian.faceship.ui.system.safeDrawingAboveGestures
import jr.brian.faceship.ui.theme.FsDeckPreviews
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsRailPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val PLAY_WEIGHT = 1.4f

/** The bottom screen's control deck wired to the shared [deck], [settings], [cheats] and the home screen's [mods]. */
@Composable
fun ControlDeckRoute(
    deck: DeckViewModel,
    mods: ModsViewModel,
    settings: SettingsViewModel,
    safeMode: SafeModeViewModel,
    loadouts: LoadoutsViewModel,
    cheats: CheatsViewModel,
    discover: @Composable (Modifier) -> Unit,
    modifier: Modifier = Modifier,
    form: DeckForm = DeckForm.Screen,
) {
    val deckState by deck.state.collectAsStateWithLifecycle()
    val modsState by mods.state.collectAsStateWithLifecycle()
    val settingsState by settings.state.collectAsStateWithLifecycle()
    val safeModeState by safeMode.state.collectAsStateWithLifecycle()
    val loadoutsState by loadouts.state.collectAsStateWithLifecycle()
    val cheatsState by cheats.state.collectAsStateWithLifecycle()
    LaunchedEffect(loadouts, mods) {
        loadouts.effects.collect { effect ->
            when (effect) {
                is LoadoutsEffect.Apply -> mods.onIntent(ModsIntent.ApplyLoadout(effect.mods))
            }
        }
    }
    ControlDeck(
        tab = deckState.tab,
        mods = modsState,
        onSelectTab = { deck.onIntent(DeckIntent.Select(it)) },
        onModsIntent = mods::onIntent,
        discover = discover,
        modifier = modifier,
        settings = settingsState,
        onSettingsIntent = settings::onIntent,
        suggestedOff = safeModeState.crash?.let { suspectMod(safeModeState.lastEnabledMod, modsState.mods) },
        loadouts = loadoutsState,
        onLoadoutsIntent = loadouts::onIntent,
        cheats = cheatsState,
        onCheatsIntent = cheats::onIntent,
        form = form,
        typing = deckState.typing,
    )
}

/**
 * The tabs across the top, the selected tab's panel, and Import and "Play (n mods)" fixed at the
 * bottom end, the same on every tab. Panels scroll inside their own space above that row. While a
 * loadout name or a Discover search is typed ([typing]) the row steps aside, so the field and the
 * whole keyboard fit. Touch only on the bottom screen ([DeckForm.Screen]). On one screen its
 * controls also take gamepad focus: as the [DeckForm.Rail] it is narrower and has no Import and
 * Play row (the showcase beside it has Play), so panels take the full height and Import sits on
 * the Loadout picker's row; [DeckForm.Stacked] under the showcase keeps the row in the thumb zone
 * and, on Settings, leaves the panel to the showcase. On one screen Cheats is the showcase's only
 * ([deckPanelShown]); the rail then keeps just its tabs. The system bars are hidden, so the row sits
 * a small margin from the bottom edge and the panels get the height: a tap there still reaches
 * it, only a swipe up from the edge brings the bars back.
 */
@Composable
fun ControlDeck(
    tab: DeckTab,
    mods: ModsUiState,
    onSelectTab: (DeckTab) -> Unit,
    onModsIntent: (ModsIntent) -> Unit,
    discover: @Composable (Modifier) -> Unit,
    modifier: Modifier = Modifier,
    settings: SettingsUiState = SettingsUiState(),
    onSettingsIntent: (SettingsIntent) -> Unit = {},
    suggestedOff: String? = null,
    loadouts: LoadoutsUiState = LoadoutsUiState(),
    onLoadoutsIntent: (LoadoutsIntent) -> Unit = {},
    cheats: CheatsUiState = CheatsUiState(),
    onCheatsIntent: (CheatsIntent) -> Unit = {},
    form: DeckForm = DeckForm.Screen,
    typing: Boolean = false,
) {
    val keyboardOpen = deckKeyboardOpen(tab = tab, naming = loadouts.naming, typing = typing)
    val panel = deckPanelShown(form, tab)
    val size = if (panel || form == DeckForm.Rail) Modifier.fillMaxSize() else Modifier.fillMaxWidth()
    NebulaBackground(modifier = modifier.then(size)) {
        Column(
            modifier = Modifier
                .then(size)
                .windowInsetsPadding(deckInsets(form))
                .padding(deckPadding(form)),
            verticalArrangement = Arrangement.spacedBy(deckGap(form)),
        ) {
            DeckTabs(
                selected = tab,
                onSelect = onSelectTab,
                compact = form == DeckForm.Rail,
                modifier = Modifier.fillMaxWidth(),
            )
            if (panel) {
                DeckPanel(
                    tab = tab,
                    mods = mods,
                    onModsIntent = onModsIntent,
                    discover = discover,
                    settings = settings,
                    onSettingsIntent = onSettingsIntent,
                    suggestedOff = suggestedOff,
                    loadouts = loadouts,
                    onLoadoutsIntent = onLoadoutsIntent,
                    cheats = cheats,
                    onCheatsIntent = onCheatsIntent,
                    form = form,
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                )
            }
            if (!keyboardOpen && form.actionRow) {
                DeckActions(mods = mods, onModsIntent = onModsIntent, modifier = Modifier.fillMaxWidth())
            }
        }
    }
}

/**
 * The rail keeps an even margin; the bottom screen's deck only a token one under its button row.
 * Stacked sits tighter under the showcase's divider, so a short window keeps room for the list.
 */
@Composable
private fun deckPadding(form: DeckForm): PaddingValues {
    val spacing = FsTheme.spacing
    return when (form) {
        DeckForm.Rail -> PaddingValues(spacing.lg)
        DeckForm.Screen -> PaddingValues(start = spacing.xl, top = spacing.xl, end = spacing.xl, bottom = spacing.sm)
        DeckForm.Stacked -> PaddingValues(start = spacing.lg, top = spacing.md, end = spacing.lg, bottom = spacing.sm)
    }
}

@Composable
private fun deckGap(form: DeckForm) = if (form == DeckForm.Stacked) FsTheme.spacing.md else FsTheme.spacing.lg

/** Stacked has the window's bottom edge, so its button row also clears the gesture zone there. */
@Composable
private fun deckInsets(form: DeckForm): WindowInsets =
    if (form == DeckForm.Stacked) WindowInsets.safeDrawingAboveGestures else WindowInsets.fsSafeDrawing

@Composable
private fun DeckPanel(
    tab: DeckTab,
    mods: ModsUiState,
    onModsIntent: (ModsIntent) -> Unit,
    discover: @Composable (Modifier) -> Unit,
    settings: SettingsUiState,
    onSettingsIntent: (SettingsIntent) -> Unit,
    suggestedOff: String?,
    loadouts: LoadoutsUiState,
    onLoadoutsIntent: (LoadoutsIntent) -> Unit,
    cheats: CheatsUiState,
    onCheatsIntent: (CheatsIntent) -> Unit,
    form: DeckForm,
    modifier: Modifier = Modifier,
) {
    when (tab) {
        DeckTab.Loadout -> DeckLoadout(
            state = mods,
            onIntent = onModsIntent,
            suggestedOff = suggestedOff,
            loadouts = loadouts,
            onLoadoutsIntent = onLoadoutsIntent,
            rail = form == DeckForm.Rail,
            oneScreen = form.oneScreen,
            modifier = modifier.fillMaxHeight(),
        )
        DeckTab.Discover -> discover(modifier)
        DeckTab.Cheats -> CheatsList(
            state = cheats,
            onIntent = onCheatsIntent,
            contentPadding = PaddingValues(vertical = focusEdgeRoom()),
            modifier = modifier,
        )
        DeckTab.Settings -> SettingsList(
            state = settings,
            onIntent = onSettingsIntent,
            contentPadding = PaddingValues(vertical = focusEdgeRoom()),
            onBottomScreen = form == DeckForm.Screen,
            modifier = modifier,
        )
    }
}

@Composable
private fun DeckPlaceholder(title: String, message: String, modifier: Modifier = Modifier) {
    Box(modifier = modifier, contentAlignment = Alignment.Center) {
        EmptyState(
            title = title,
            message = message,
            showMark = false,
            modifier = Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
        )
    }
}

/** Import, then a wider Play at the bottom end, equal height; Play keeps its place on every tab. */
@Composable
private fun DeckActions(mods: ModsUiState, onModsIntent: (ModsIntent) -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier.height(IntrinsicSize.Min),
        horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg),
    ) {
        TouchActionButton(
            text = stringResource(if (mods.importing) R.string.mods_importing else R.string.mods_import),
            onClick = { onModsIntent(ModsIntent.PickArchive) },
            enabled = !mods.importing,
            compact = true,
            modifier = Modifier.weight(1f).fillMaxHeight(),
        )
        TouchActionButton(
            text = playLabel(mods),
            onClick = { onModsIntent(ModsIntent.Play) },
            enabled = !mods.loading,
            primary = true,
            compact = true,
            modifier = Modifier.weight(PLAY_WEIGHT).fillMaxHeight(),
        )
    }
}

@Composable
private fun playLabel(mods: ModsUiState): String =
    when {
        mods.setupNeeded -> stringResource(R.string.home_set_up_game)
        mods.enabledCount <= 0 -> stringResource(R.string.deck_play_no_mods)
        else -> pluralStringResource(R.plurals.deck_play_mods, mods.enabledCount, mods.enabledCount)
    }

@Composable
private fun previewMods(): ModsUiState {
    val name = stringResource(R.string.preview_mod_name)
    return ModsUiState(
        loading = false,
        mods = listOf(
            ModItem(name, enabled = true, position = 1, xmls = listOf(stringResource(R.string.preview_mod_xml))),
            ModItem(stringResource(R.string.preview_mod_name_2), enabled = true, position = 2),
            ModItem(stringResource(R.string.preview_mod_name_3), enabled = false),
        ),
        selectedMod = name,
    )
}

@FsPreviews
@Composable
private fun ControlDeckLoadoutPreview() {
    FsTheme {
        ControlDeck(tab = DeckTab.Loadout, mods = previewMods(), onSelectTab = {}, onModsIntent = {}, discover = {})
    }
}

@FsPreviews
@Composable
private fun ControlDeckDiscoverPreview() {
    FsTheme {
        ControlDeck(
            tab = DeckTab.Discover,
            mods = ModsUiState(loading = false, importing = true),
            onSelectTab = {},
            onModsIntent = {},
            discover = { modifier ->
                DiscoverDeck(
                    browse = BrowseUiState(),
                    details = ModDetailsUiState(),
                    onBrowseIntent = {},
                    onDetailsIntent = {},
                    onReady = {},
                    modifier = modifier,
                )
            },
        )
    }
}

@FsRailPreviews
@Composable
private fun ControlDeckRailPreview() {
    FsTheme {
        ControlDeck(tab = DeckTab.Loadout, mods = previewMods(), onSelectTab = {}, onModsIntent = {}, discover = {}, form = DeckForm.Rail)
    }
}

@FsRailPreviews
@Composable
private fun ControlDeckRailSettingsPreview() {
    FsTheme {
        ControlDeck(tab = DeckTab.Settings, mods = previewMods(), onSelectTab = {}, onModsIntent = {}, discover = {}, form = DeckForm.Rail)
    }
}

@FsPreviews
@Composable
private fun ControlDeckSettingsPreview() {
    FsTheme {
        ControlDeck(tab = DeckTab.Settings, mods = previewMods(), onSelectTab = {}, onModsIntent = {}, discover = {})
    }
}

@FsDeckPreviews
@Composable
private fun ControlDeckNamingPreview() {
    FsTheme {
        ControlDeck(
            tab = DeckTab.Loadout,
            mods = previewMods(),
            onSelectTab = {},
            onModsIntent = {},
            discover = {},
            loadouts = LoadoutsUiState(loading = false, editor = LoadoutEditor.New),
        )
    }
}

@FsDeckPreviews
@Composable
private fun ControlDeckDiscoverReadyPreview() {
    FsTheme {
        ControlDeck(
            tab = DeckTab.Discover,
            mods = previewMods(),
            onSelectTab = {},
            onModsIntent = {},
            discover = { modifier ->
                DiscoverDeck(
                    browse = BrowseUiState(status = BrowseStatus.Ready),
                    details = ModDetailsUiState(),
                    onBrowseIntent = {},
                    onDetailsIntent = {},
                    onReady = {},
                    modifier = modifier,
                )
            },
        )
    }
}
