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

/**
 * GameBanana's mods: the list, and a mod's page on top of it. Back from a page returns to the
 * list (cancelling a download first); [onExit] (Back to Home after an install) leaves Discover for
 * the Loadout, which lists the new mod turned off.
 */
@Composable
fun BrowseRoute(
    browse: BrowseViewModel,
    details: ModDetailsViewModel,
    onExit: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by browse.state.collectAsStateWithLifecycle()
    val detailsState by details.state.collectAsStateWithLifecycle()
    // Kept here so the list keeps its place while a mod's page is open.
    val gridState = rememberLazyGridState()
    var returnTo by rememberSaveable { mutableStateOf<Long?>(null) }
    if (detailsState.open) {
        // Set while the page shows, so the card takes focus back once the list returns.
        LaunchedEffect(detailsState.mod?.id) { returnTo = detailsState.mod?.id }
        // Back cancels a download first; the short unzip that follows can't be stopped, so it waits.
        BackHandler {
            when (detailsState.install) {
                is InstallStatus.Downloading -> details.onIntent(ModDetailsIntent.CancelInstall)
                is InstallStatus.Installing -> Unit
                else -> details.onIntent(ModDetailsIntent.Close)
            }
        }
        ModDetailsScreen(
            state = detailsState,
            onIntent = details::onIntent,
            onBackHome = onExit,
            modifier = modifier,
        )
    } else {
        BrowseScreen(
            state = state,
            onIntent = browse::onIntent,
            onOpen = { mod -> details.onIntent(ModDetailsIntent.Open(mod)) },
            modifier = modifier,
            gridState = gridState,
            restoreFocusTo = returnTo,
            onFocusRestored = { returnTo = null },
        )
    }
}
