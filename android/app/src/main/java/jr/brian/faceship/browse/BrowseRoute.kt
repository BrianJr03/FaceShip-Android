package jr.brian.faceship.browse

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.deck.LocalDeckBelow
import jr.brian.faceship.home.ModsIntent

/**
 * GameBanana's mods: the list, a mod's page on top of it, and Turn on and play once an install
 * finishes. Back from a page returns to the same card (cancelling its download first). The deck
 * searches (on the bottom screen with [twoScreens], else the rail beside this), so the list has no
 * search field and tells the deck which card has focus. [onModsIntent] turns installed mods on
 * and plays; while [setupNeeded], the ready offer sets up the game instead of playing.
 */
@Composable
fun BrowseRoute(
    browse: BrowseViewModel,
    details: ModDetailsViewModel,
    twoScreens: Boolean,
    onModsIntent: (ModsIntent) -> Unit,
    modifier: Modifier = Modifier,
    setupNeeded: Boolean = false,
) {
    val state by browse.state.collectAsStateWithLifecycle()
    val detailsState by details.state.collectAsStateWithLifecycle()
    // Kept here so the list keeps its place while a mod's page or the offer is open.
    val gridState = rememberLazyGridState()
    var returnTo by rememberSaveable { mutableStateOf<Long?>(null) }
    // Mods may have come or gone (an import, a delete) since Discover last showed.
    LaunchedEffect(Unit) { details.onIntent(ModDetailsIntent.RefreshInstalled) }
    when {
        detailsState.readyToPlay -> {
            // The card to come back to, if the install was started from the deck over the list.
            LaunchedEffect(Unit) { if (!detailsState.open) returnTo = detailsState.focused?.id }
            val answer: (ReadyAnswer) -> Unit = { answerReady(it, detailsState, details::onIntent, onModsIntent) }
            BackHandler { answer(ReadyAnswer.NotNow) }
            ReadyToPlayScreen(
                modName = detailsState.installTarget?.modName.orEmpty(),
                onAnswer = answer,
                modifier = modifier,
                on = detailsState.readyOn,
                setupNeeded = setupNeeded,
            )
        }
        detailsState.open -> {
            // Set while the page shows, so the card takes focus back once the list returns.
            LaunchedEffect(detailsState.mod?.id) { returnTo = detailsState.mod?.id }
            // Back cancels this page's download first; the short unpacking that follows can't be stopped.
            BackHandler {
                when {
                    detailsState.pageDownloading -> details.onIntent(ModDetailsIntent.CancelInstall)
                    detailsState.install is InstallStatus.Installing &&
                        detailsState.installTarget?.modId == detailsState.mod?.id -> Unit
                    else -> details.onIntent(ModDetailsIntent.Close)
                }
            }
            ModDetailsScreen(state = detailsState, onIntent = details::onIntent, modifier = modifier)
        }
        else -> BrowseScreen(
            state = state,
            onIntent = browse::onIntent,
            onOpen = { mod -> details.onIntent(ModDetailsIntent.Open(mod)) },
            modifier = modifier,
            gridState = gridState,
            restoreFocusTo = returnTo,
            onFocusRestored = { returnTo = null },
            showSearch = false,
            onFocusMod = { mod -> details.onIntent(ModDetailsIntent.Focus(mod)) },
            deckHintRes = when {
                twoScreens -> R.string.discover_deck_hint
                LocalDeckBelow.current -> R.string.discover_stacked_hint
                else -> R.string.discover_rail_hint
            },
            gamepadFilters = twoScreens,
            isInstalled = detailsState.installed::has,
        )
    }
}
