package jr.brian.faceship

import android.content.Intent
import android.os.Bundle
import android.util.Log
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.setSingletonImageLoaderFactory
import dagger.hilt.android.AndroidEntryPoint
import jr.brian.faceship.browse.BrowseRoute
import jr.brian.faceship.browse.BrowseViewModel
import jr.brian.faceship.browse.DiscoverDeckRoute
import jr.brian.faceship.browse.GbImages
import jr.brian.faceship.browse.ModDetailsViewModel
import jr.brian.faceship.deck.ControlDeckRoute
import jr.brian.faceship.deck.DeckIntent
import jr.brian.faceship.deck.DeckKeyCallback
import jr.brian.faceship.deck.DeckKey
import jr.brian.faceship.deck.DeckKeys
import jr.brian.faceship.deck.DeckTab
import jr.brian.faceship.deck.DeckViewModel
import jr.brian.faceship.deck.LoadoutShowcaseRoute
import jr.brian.faceship.deck.SettingsShowcase
import jr.brian.faceship.deck.TopShowcase
import jr.brian.faceship.dual.BottomScreenController
import jr.brian.faceship.dual.BottomScreenPresentation
import jr.brian.faceship.home.HomeEffects
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.loadouts.LoadoutsViewModel
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.settings.SettingsIntent
import jr.brian.faceship.settings.SettingsViewModel
import jr.brian.faceship.ui.components.LocalShipPlacement
import jr.brian.faceship.ui.components.ShipPlacement
import jr.brian.faceship.ui.focus.ActivationFallback
import jr.brian.faceship.ui.focus.LocalActivationFallback
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The launcher. Lives in the main process and never loads the game's libraries. With two screens
 * the bottom one is the control deck and this activity's window is the showcase that follows its
 * tab; L1/R1 switch the tab and Start plays from anywhere on the top screen. One screen: the
 * Loadout, with Import and Discover as rows under it.
 */
@AndroidEntryPoint
class HomeActivity : ComponentActivity() {

    private val mods: ModsViewModel by viewModels()
    private val safeMode: SafeModeViewModel by viewModels()
    private val deck: DeckViewModel by viewModels()
    private val settings: SettingsViewModel by viewModels()
    private val loadouts: LoadoutsViewModel by viewModels()

    // Only made once Discover first shows: Browse loads GameBanana's list as it starts.
    private val browse: BrowseViewModel by viewModels()
    private val details: ModDetailsViewModel by viewModels()
    private val activationFallback = ActivationFallback()
    private lateinit var bottomScreen: BottomScreenController
    private var deckShowing by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            setSingletonImageLoaderFactory(GbImages::imageLoader)
            CompositionLocalProvider(LocalActivationFallback provides activationFallback) {
                AppTheme { Showcase() }
            }
        }
        // Runs after the views and this activity passed on a key.
        window.decorView.addOnUnhandledKeyEventListener { _, event ->
            activationFallback.onUnhandledKey(event).also { used ->
                if (used && event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                    Log.i(TAG, "key ${event.keyCode} missed Compose; activated the focused control")
                }
            }
        }
        bottomScreen = BottomScreenController(
            activity = this,
            presentation = { display ->
                BottomScreenPresentation(this, display) {
                    AppTheme {
                        ControlDeckRoute(
                            deck = deck,
                            mods = mods,
                            settings = settings,
                            safeMode = safeMode,
                            loadouts = loadouts,
                            discover = { modifier ->
                                DiscoverDeckRoute(browse = browse, details = details, onModsIntent = mods::onIntent, modifier = modifier)
                            },
                        )
                    }
                }
            },
            onShowingChanged = { deckShowing = it },
        )
        lifecycle.addObserver(bottomScreen)
        // Ahead of the views, so a text field or list never swallows the deck's buttons.
        window.callback = DeckKeyCallback(window.callback, ::onDeckKey)
        if (savedInstanceState == null && BuildConfig.DEV_EXTRAS &&
            intent.getBooleanExtra(EXTRA_AUTOSTART, false)
        ) {
            startGame()
        }
    }

    /** True when [event] was a deck button (L1, R1, Start), handled on its first down. */
    private fun onDeckKey(event: KeyEvent): Boolean {
        val key = DeckKeys.of(event.keyCode) ?: return false
        // Tabs only switch while the deck shows them; one screen keeps the Loadout until T24's rail.
        if (key != DeckKey.Play && !bottomScreen.showing) return false
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
            when (key) {
                DeckKey.PreviousTab -> deck.onIntent(DeckIntent.Previous)
                DeckKey.NextTab -> deck.onIntent(DeckIntent.Next)
                DeckKey.Play -> mods.onIntent(ModsIntent.Play)
            }
        }
        return true
    }

    /** [FsTheme] with the player's settings, so a change shows on both screens at once. */
    @Composable
    private fun AppTheme(content: @Composable () -> Unit) {
        val settingsState by settings.state.collectAsStateWithLifecycle()
        FsTheme(animateStars = settingsState.animateStars, content = content)
    }

    /** The top screen's ship goes where the player drags it, saved with the settings. */
    @Composable
    private fun ShipPlacementProvider(content: @Composable () -> Unit) {
        val settingsState by settings.state.collectAsStateWithLifecycle()
        val position = settingsState.shipPosition
        val placement = remember(position) {
            ShipPlacement(
                position = position?.let { Offset(it.x, it.y) },
                onMoved = { settings.onIntent(SettingsIntent.MoveShip(it.x, it.y)) },
            )
        }
        CompositionLocalProvider(LocalShipPlacement provides placement, content = content)
    }

    @Composable
    private fun Showcase() = ShipPlacementProvider {
        val deckState by deck.state.collectAsStateWithLifecycle()
        val toLoadout = { deck.onIntent(DeckIntent.Select(DeckTab.Loadout)) }
        HomeEffects(viewModel = mods, safeMode = safeMode, onPlay = ::startGame, refreshKey = deckState.tab)
        TopShowcase(
            tab = deckState.tab,
            onBackToLoadout = toLoadout,
            loadout = {
                LoadoutShowcaseRoute(
                    mods = mods,
                    safeMode = safeMode,
                    deckShowing = deckShowing,
                    onBrowse = { deck.onIntent(DeckIntent.Select(DeckTab.Discover)) },
                )
            },
            discover = {
                BrowseRoute(
                    browse = browse,
                    details = details,
                    twoScreens = deckShowing,
                    onModsIntent = mods::onIntent,
                )
            },
            settings = {
                val settingsState by settings.state.collectAsStateWithLifecycle()
                SettingsShowcase(state = settingsState, onIntent = settings::onIntent, effects = settings.effects)
            },
        )
    }

    /** With [noMods], this run only skips the mods (safe mode after a crash). */
    private fun startGame(noMods: Boolean = false) {
        val game = Intent(this, GameActivity::class.java)
        if (noMods) game.putExtra(GameActivity.EXTRA_NO_MODS, true)
        if (BuildConfig.DEV_EXTRAS) {
            DEV_STRING_EXTRAS.forEach { key ->
                intent.getStringExtra(key)?.let { game.putExtra(key, it) }
            }
        }
        startActivity(game)
    }

    private companion object {
        const val TAG = "HomeActivity"

        /** adb: am start -n jr.brian.faceship/.HomeActivity --ez autostart true */
        const val EXTRA_AUTOSTART = "autostart"

        /** Read by GameActivity: extra game options and the driver choice. */
        val DEV_STRING_EXTRAS = listOf("args", "driver")
    }
}
