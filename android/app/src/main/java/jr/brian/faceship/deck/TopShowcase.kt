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
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.settings.SettingsEffect
import jr.brian.faceship.settings.SettingsEffects
import jr.brian.faceship.settings.SettingsIntent
import jr.brian.faceship.settings.SettingsList
import jr.brian.faceship.settings.SettingsUiState
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.focus.listEndMargin
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow

/**
 * The top screen: whatever the deck's [tab] shows, driven by the gamepad. Only the selected tab
 * is composed, so each one starts with its own first focus. B on any tab but Loadout goes back to
 * it (a mod page's own Back runs first).
 */
@Composable
fun TopShowcase(
    tab: DeckTab,
    onBackToLoadout: () -> Unit,
    loadout: @Composable () -> Unit,
    discover: @Composable () -> Unit,
    settings: @Composable () -> Unit,
    modifier: Modifier = Modifier,
) {
    BackHandler(enabled = tab != DeckTab.Loadout, onBack = onBackToLoadout)
    Box(modifier = modifier.fillMaxSize()) {
        when (tab) {
            DeckTab.Loadout -> loadout()
            DeckTab.Discover -> discover()
            DeckTab.Settings -> settings()
        }
    }
}

/**
 * Settings on the top screen: the title, then the [SettingsList] with focus on its first row, or
 * on the "Use the second screen" switch when flipping it just swapped the layout (two screens and
 * the rail each compose their own showcase), so the gamepad stays where it was. No planet here: the rows run the full width under it. It opens the share sheet for [effects],
 * whichever screen asked.
 */
@Composable
fun SettingsShowcase(
    state: SettingsUiState,
    onIntent: (SettingsIntent) -> Unit,
    modifier: Modifier = Modifier,
    effects: Flow<SettingsEffect> = emptyFlow(),
) {
    SettingsEffects(effects)
    val first = remember { FocusRequester() }
    val screenSwitch = remember { FocusRequester() }
    // Read as this showcase composes, before the one it replaces is disposed and spends it.
    val startOnScreenSwitch = remember { state.refocusScreenSwitch }
    val currentOnIntent by rememberUpdatedState(onIntent)
    LaunchedEffect(Unit) {
        withFrameNanos { }
        val onSwitch = startOnScreenSwitch && runCatching { screenSwitch.requestFocus() }.isSuccess
        if (!onSwitch) runCatching { first.requestFocus() }
        if (startOnScreenSwitch) currentOnIntent(SettingsIntent.ScreenSwitchRefocusDone)
    }
    DisposableEffect(Unit) {
        onDispose { currentOnIntent(SettingsIntent.ScreenSwitchRefocusDone) }
    }
    NebulaBackground(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing),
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
                contentPadding = PaddingValues(
                    start = FsTheme.spacing.xl,
                    top = FsTheme.spacing.xl,
                    end = FsTheme.spacing.xl,
                    bottom = listEndMargin(),
                ),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@FsPreviews
@Composable
private fun SettingsShowcasePreview() {
    FsTheme {
        SettingsShowcase(state = SettingsUiState(), onIntent = {})
    }
}
