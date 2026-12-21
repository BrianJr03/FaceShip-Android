package jr.brian.faceship.browse

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.setSingletonImageLoaderFactory
import dagger.hilt.android.AndroidEntryPoint
import jr.brian.faceship.ui.theme.FsTheme

/**
 * GameBanana's mods: the list, and a mod's page on top of it. Back from a page returns to the
 * list (cancelling a download first); back from the list, or Back to Home after an install,
 * returns to Home, which lists the new mod turned off.
 */
@AndroidEntryPoint
class BrowseActivity : ComponentActivity() {

    private val browse: BrowseViewModel by viewModels()
    private val details: ModDetailsViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            setSingletonImageLoaderFactory(GbImages::imageLoader)
            FsTheme {
                BrowseRoute(browse = browse, details = details, onExit = ::finish)
            }
        }
    }
}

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
