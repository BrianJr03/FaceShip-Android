package jr.brian.faceship.deck

import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.loadouts.LoadoutsUiState
import jr.brian.faceship.settings.SettingsUiState
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.focus.isBackKey
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsSingleScreenPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val RAIL_SHARE = 0.35f
private const val RAIL_MAX_SHARE = 0.5f
internal val RailMinWidth = 320.dp

/** Half the width at most, even where that is under [RailMinWidth] (a phone held upright). */
internal fun railWidth(maxWidth: Dp): Dp =
    (maxWidth * RAIL_SHARE).coerceAtLeast(RailMinWidth).coerceAtMost(maxWidth * RAIL_MAX_SHARE)

/**
 * One screen: the [showcase] with the deck docked beside it as a [rail] about a third of the
 * width (wider on a narrow screen, so its tabs and keys stay usable). The rail's controls take
 * gamepad focus; Select ([RailFocusIntent.Switch]) moves focus between the halves, returning to
 * where it last was in each, and B in the rail goes back to the showcase.
 */
@Composable
fun RailLayout(
    focus: RailFocusState,
    onFocusIntent: (RailFocusIntent) -> Unit,
    showcase: @Composable () -> Unit,
    rail: @Composable () -> Unit,
    modifier: Modifier = Modifier,
) {
    val requesters = remember { DeckPane.entries.associateWith { FocusRequester() } }
    val currentOnFocusIntent by rememberUpdatedState(onFocusIntent)
    LaunchedEffect(focus.moveTo) {
        val target = focus.moveTo ?: return@LaunchedEffect
        runCatching { requesters.getValue(target).requestFocus(FocusDirection.Enter) }
        currentOnFocusIntent(RailFocusIntent.Moved)
    }
    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val railWidth = railWidth(maxWidth)
        Row(modifier = Modifier.fillMaxSize()) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .pane(DeckPane.Showcase, requesters.getValue(DeckPane.Showcase), onFocusIntent),
            ) {
                showcase()
            }
            Box(
                modifier = Modifier
                    .width(FsTheme.focus.borderWidth)
                    .fillMaxHeight()
                    .background(FsTheme.colors.glassBorder),
            )
            Box(
                modifier = Modifier
                    .width(railWidth)
                    .fillMaxHeight()
                    .onKeyEvent { event ->
                        if (!event.isBackKey()) return@onKeyEvent false
                        if (event.type == KeyEventType.KeyDown && event.nativeKeyEvent.repeatCount == 0) {
                            onFocusIntent(RailFocusIntent.Back)
                        }
                        true
                    }
                    .pane(DeckPane.Rail, requesters.getValue(DeckPane.Rail), onFocusIntent),
            ) {
                CompositionLocalProvider(LocalDeckGamepad provides true, content = rail)
            }
        }
    }
}

private fun Modifier.pane(
    pane: DeckPane,
    requester: FocusRequester,
    onFocusIntent: (RailFocusIntent) -> Unit,
): Modifier = focusRequester(requester)
    .onFocusChanged { if (it.hasFocus) onFocusIntent(RailFocusIntent.Entered(pane)) }
    .focusRestorer()
    .focusGroup()

@FsPreviews
@Composable
private fun RailLayoutPreview() {
    FsTheme {
        RailLayout(
            focus = RailFocusState(),
            onFocusIntent = {},
            showcase = { SettingsShowcase(state = SettingsUiState(), onIntent = {}) },
            rail = {
                ControlDeck(
                    tab = DeckTab.Settings,
                    mods = ModsUiState(loading = false),
                    onSelectTab = {},
                    onModsIntent = {},
                    discover = {},
                    rail = true,
                )
            },
        )
    }
}

@FsSingleScreenPreviews
@Composable
private fun RailLayoutLoadoutPreview() {
    FsTheme {
        val name = stringResource(R.string.preview_mod_name)
        val mods = ModsUiState(
            loading = false,
            mods = listOf(
                ModItem(name, enabled = true, position = 1, xmls = listOf(stringResource(R.string.preview_mod_xml))),
                ModItem(stringResource(R.string.preview_mod_name_2), enabled = false),
            ),
            selectedMod = name,
        )
        RailLayout(
            focus = RailFocusState(),
            onFocusIntent = {},
            showcase = { LoadoutShowcase(state = mods, onIntent = {}, deckShowing = false, onMods = {}) },
            rail = {
                ControlDeck(
                    tab = DeckTab.Loadout,
                    mods = mods,
                    onSelectTab = {},
                    onModsIntent = {},
                    discover = {},
                    loadouts = LoadoutsUiState(loading = false),
                    rail = true,
                )
            },
        )
    }
}
