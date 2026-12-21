package jr.brian.faceship.deck

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.browse.BrowseScreen
import jr.brian.faceship.browse.BrowseStatus
import jr.brian.faceship.browse.BrowseUiState
import jr.brian.faceship.browse.DiscoverDeck
import jr.brian.faceship.browse.ModDetailsUiState
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.home.previewSetup
import jr.brian.faceship.loadouts.LoadoutEditor
import jr.brian.faceship.loadouts.LoadoutsUiState
import jr.brian.faceship.settings.SettingsUiState
import jr.brian.faceship.ui.theme.FsSingleScreenPreviews
import jr.brian.faceship.ui.theme.FsStackedPreviews
import jr.brian.faceship.ui.theme.FsTheme

@Composable
private fun stackedMods(): ModsUiState {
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

@Composable
private fun StackedPreview(
    tab: DeckTab,
    mods: ModsUiState,
    showcase: @Composable () -> Unit,
    loadouts: LoadoutsUiState = LoadoutsUiState(loading = false),
    typing: Boolean = false,
    discover: @Composable (Modifier) -> Unit = {},
) {
    StackedLayout(
        focus = RailFocusState(),
        onFocusIntent = {},
        showcase = showcase,
        deck = {
            ControlDeck(
                tab = tab,
                mods = mods,
                onSelectTab = {},
                onModsIntent = {},
                discover = discover,
                loadouts = loadouts,
                form = DeckForm.Stacked,
                typing = typing,
            )
        },
        showcaseShown = !deckKeyboardOpen(tab, naming = loadouts.naming, typing = typing),
        panelShown = deckPanelShown(DeckForm.Stacked, tab),
    )
}

@Composable
private fun PreviewDiscoverDeck(modifier: Modifier, typing: Boolean = false) {
    DiscoverDeck(
        browse = BrowseUiState(status = BrowseStatus.Ready),
        details = ModDetailsUiState(),
        onBrowseIntent = {},
        onDetailsIntent = {},
        onReady = {},
        typing = typing,
        rail = true,
        modifier = modifier,
    )
}

@FsStackedPreviews
@Composable
private fun StackedLoadoutPreview() {
    FsTheme {
        val mods = stackedMods()
        StackedPreview(
            tab = DeckTab.Loadout,
            mods = mods,
            showcase = { LoadoutShowcase(state = mods, onIntent = {}, deckShowing = false, onMods = {}) },
        )
    }
}

@FsStackedPreviews
@Composable
private fun StackedSetupPreview() {
    FsTheme {
        val mods = ModsUiState(loading = false, setup = previewSetup())
        StackedPreview(
            tab = DeckTab.Loadout,
            mods = mods,
            showcase = { LoadoutShowcase(state = mods, onIntent = {}, deckShowing = false, onMods = {}) },
        )
    }
}

@FsStackedPreviews
@Composable
private fun StackedDiscoverPreview() {
    FsTheme {
        StackedPreview(
            tab = DeckTab.Discover,
            mods = stackedMods(),
            showcase = { BrowseScreen(state = BrowseUiState(status = BrowseStatus.Ready), onIntent = {}, onOpen = {}, showSearch = false) },
            discover = { modifier -> PreviewDiscoverDeck(modifier) },
        )
    }
}

/** One settings list, in the showcase; the deck keeps its tabs and its Import and Play row. */
@FsStackedPreviews
@Composable
private fun StackedSettingsPreview() {
    FsTheme {
        StackedPreview(
            tab = DeckTab.Settings,
            mods = stackedMods(),
            showcase = { SettingsShowcase(state = SettingsUiState(), onIntent = {}) },
        )
    }
}

/** Naming a loadout: the showcase steps aside so the field and the keyboard get the whole height. */
@FsStackedPreviews
@Composable
private fun StackedNamingPreview() {
    FsTheme {
        val mods = stackedMods()
        StackedPreview(
            tab = DeckTab.Loadout,
            mods = mods,
            loadouts = LoadoutsUiState(loading = false, editor = LoadoutEditor.New),
            showcase = { LoadoutShowcase(state = mods, onIntent = {}, deckShowing = false, onMods = {}) },
        )
    }
}

@FsStackedPreviews
@Composable
private fun StackedSearchPreview() {
    FsTheme {
        StackedPreview(
            tab = DeckTab.Discover,
            mods = stackedMods(),
            typing = true,
            showcase = { BrowseScreen(state = BrowseUiState(status = BrowseStatus.Ready), onIntent = {}, onOpen = {}, showSearch = false) },
            discover = { modifier -> PreviewDiscoverDeck(modifier, typing = true) },
        )
    }
}

/** The same content routed by the window: stacked on a phone held upright, the rail on the Thor. */
@FsStackedPreviews
@FsSingleScreenPreviews
@Composable
private fun SingleScreenLayoutPreview() {
    FsTheme {
        val mods = stackedMods()
        SingleScreenLayout(
            focus = RailFocusState(),
            onFocusIntent = {},
            tab = DeckTab.Loadout,
            keyboardOpen = false,
            showcase = { LoadoutShowcase(state = mods, onIntent = {}, deckShowing = false, onMods = {}) },
            deck = { form ->
                ControlDeck(
                    tab = DeckTab.Loadout,
                    mods = mods,
                    onSelectTab = {},
                    onModsIntent = {},
                    discover = {},
                    loadouts = LoadoutsUiState(loading = false),
                    form = form,
                )
            },
        )
    }
}
