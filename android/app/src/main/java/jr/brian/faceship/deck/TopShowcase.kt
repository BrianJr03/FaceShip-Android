package jr.brian.faceship.deck

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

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
    modifier: Modifier = Modifier,
) {
    BackHandler(enabled = tab != DeckTab.Loadout, onBack = onBackToLoadout)
    Box(modifier = modifier.fillMaxSize()) {
        when (tab) {
            DeckTab.Loadout -> loadout()
            DeckTab.Discover -> discover()
            DeckTab.Settings -> SettingsShowcase(onBack = onBackToLoadout)
        }
    }
}

/** Settings' placeholder, with Back to Loadout focused so the gamepad always has a target. */
@Composable
fun SettingsShowcase(onBack: () -> Unit, modifier: Modifier = Modifier) {
    val back = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { back.requestFocus() }
    }
    NebulaBackground(planet = true, modifier = modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing),
            contentAlignment = Alignment.Center,
        ) {
            EmptyState(
                title = stringResource(R.string.showcase_settings_title),
                message = stringResource(R.string.showcase_settings_message),
                modifier = Modifier.verticalScroll(rememberScrollState()),
                action = {
                    FsButton(
                        text = stringResource(R.string.showcase_back_to_loadout),
                        onClick = onBack,
                        modifier = Modifier.focusRequester(back),
                    )
                },
            )
        }
    }
}

@FsPreviews
@Composable
private fun SettingsShowcasePreview() {
    FsTheme {
        SettingsShowcase(onBack = {})
    }
}
