package jr.brian.faceship.deck

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.LifecycleResumeEffect
import jr.brian.faceship.R
import jr.brian.faceship.settings.SettingsEffect
import jr.brian.faceship.settings.SettingsEffects
import jr.brian.faceship.settings.SettingsIntent
import jr.brian.faceship.settings.SettingsList
import jr.brian.faceship.settings.SettingsStartFocus
import jr.brian.faceship.settings.SettingsUiState
import jr.brian.faceship.settings.ThemeArtReadySnackbar
import jr.brian.faceship.ui.components.LocalShowcaseGround
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.focus.listEndMargin
import jr.brian.faceship.ui.system.fsSafeDrawing
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow

/**
 * The top screen: whatever the deck's [tab] shows, driven by the gamepad, on the showcase ground
 * ([LocalShowcaseGround]). Only the selected tab
 * is composed, so each one starts with its own first focus. B on any tab but Loadout goes back to
 * it (a mod page's own Back runs first).
 */
@Composable
fun TopShowcase(
    tab: DeckTab,
    onBackToLoadout: () -> Unit,
    loadout: @Composable () -> Unit,
    discover: @Composable () -> Unit,
    cheats: @Composable () -> Unit,
    settings: @Composable () -> Unit,
    modifier: Modifier = Modifier,
) {
    BackHandler(enabled = tab != DeckTab.Loadout, onBack = onBackToLoadout)
    Box(modifier = modifier.fillMaxSize()) {
        CompositionLocalProvider(LocalShowcaseGround provides true) {
            when (tab) {
                DeckTab.Loadout -> loadout()
                DeckTab.Discover -> discover()
                DeckTab.Cheats -> cheats()
                DeckTab.Settings -> settings()
            }
        }
    }
}

/**
 * Settings on the top screen: the title, then the [SettingsList] with focus on its first row, or
 * on the "Use the second screen" switch when flipping it just swapped the layout (two screens and
 * the rail each compose their own showcase), so the gamepad stays where it was. No planet here:
 * the rows run the full width under it. It opens the share sheet for [effects], whichever screen
 * asked, and says "Galaxy theme ready." when a build the player started ends with art.
 */
@Composable
fun SettingsShowcase(
    state: SettingsUiState,
    onIntent: (SettingsIntent) -> Unit,
    modifier: Modifier = Modifier,
    effects: Flow<SettingsEffect> = emptyFlow(),
) {
    SettingsEffects(effects, onIntent)
    val first = remember { FocusRequester() }
    val screenSwitch = remember { FocusRequester() }
    // The rail's showcase is subcomposed during layout, after the replaced one is gone: whatever
    // is pending then is ours, so going away never spends it.
    val pending = remember { state.refocusScreenSwitch }
    val startFocus = remember { state.startFocus }
    var switchFocused by remember { mutableStateOf(false) }
    val currentOnIntent by rememberUpdatedState(onIntent)
    // The launcher's pin confirmation pauses the app; coming back is when to ask what it did.
    LifecycleResumeEffect(Unit) {
        currentOnIntent(SettingsIntent.AppIconVisible(true))
        onPauseOrDispose { currentOnIntent(SettingsIntent.AppIconVisible(false)) }
    }
    LaunchedEffect(Unit) {
        withFrameNanos { }
        val onSwitch = startFocus == SettingsStartFocus.ScreenSwitch &&
            focusScreenSwitch(screenSwitch) { switchFocused }
        if (!onSwitch) runCatching { first.requestFocus() }
        if (pending) currentOnIntent(SettingsIntent.ScreenSwitchRefocusDone)
    }
    NebulaBackground(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.fsSafeDrawing),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        ) {
            Text(
                text = stringResource(R.string.settings_title),
                style = FsTheme.typography.display,
                color = FsTheme.colors.textPrimary,
                modifier = Modifier
                    .padding(start = FsTheme.spacing.xl, top = FsTheme.spacing.xl, end = FsTheme.spacing.xl)
                    .semantics { heading() },
            )
            SettingsList(
                state = state,
                onIntent = onIntent,
                firstRow = first,
                screenSwitch = screenSwitch,
                onScreenSwitchFocus = { switchFocused = it },
                contentPadding = PaddingValues(
                    start = FsTheme.spacing.xl,
                    top = FsTheme.spacing.xl,
                    end = FsTheme.spacing.xl,
                    bottom = listEndMargin(),
                ),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        ThemeArtReadySnackbar(
            readyCount = state.themeArtReadyCount,
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .windowInsetsPadding(WindowInsets.fsSafeDrawing)
                .padding(FsTheme.spacing.xl),
        )
    }
}

/**
 * Asks for the switch until it holds focus a frame later, for up to [SCREEN_SWITCH_FOCUS_FRAMES]:
 * the swapped-out layout's focus going away can hand focus to the first row after the first ask.
 */
private suspend fun focusScreenSwitch(switch: FocusRequester, focused: () -> Boolean): Boolean {
    repeat(SCREEN_SWITCH_FOCUS_FRAMES) {
        runCatching { switch.requestFocus() }
        withFrameNanos { }
        if (focused()) return true
    }
    return false
}

private const val SCREEN_SWITCH_FOCUS_FRAMES = 10

@FsPreviews
@Composable
private fun SettingsShowcasePreview() {
    FsTheme {
        SettingsShowcase(state = SettingsUiState(), onIntent = {})
    }
}
