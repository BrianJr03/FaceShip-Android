package jr.brian.faceship

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.util.Log
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.toArgb
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import coil3.compose.setSingletonImageLoaderFactory
import dagger.hilt.android.AndroidEntryPoint
import javax.inject.Inject
import jr.brian.faceship.browse.BrowseRoute
import jr.brian.faceship.browse.BrowseViewModel
import jr.brian.faceship.browse.DiscoverDeckRoute
import jr.brian.faceship.browse.GbImages
import jr.brian.faceship.browse.ModDetailsViewModel
import jr.brian.faceship.cheats.CheatsEffects
import jr.brian.faceship.cheats.CheatsIntent
import jr.brian.faceship.cheats.CheatsShowcase
import jr.brian.faceship.cheats.CheatsViewModel
import jr.brian.faceship.deck.ControlDeckRoute
import jr.brian.faceship.deck.DeckForm
import jr.brian.faceship.deck.DeckIntent
import jr.brian.faceship.deck.DeckKeyCallback
import jr.brian.faceship.deck.DeckKey
import jr.brian.faceship.deck.DeckKeys
import jr.brian.faceship.deck.DeckPane
import jr.brian.faceship.deck.DeckTab
import jr.brian.faceship.deck.DeckViewModel
import jr.brian.faceship.deck.RailFocusIntent
import jr.brian.faceship.deck.RailFocusState
import jr.brian.faceship.deck.LoadoutShowcaseRoute
import jr.brian.faceship.deck.SettingsShowcase
import jr.brian.faceship.deck.SingleScreenLayout
import jr.brian.faceship.deck.TopShowcase
import jr.brian.faceship.deck.deckKeyboardOpen
import jr.brian.faceship.deck.reduce
import jr.brian.faceship.deck.restoredRailFocus
import jr.brian.faceship.dual.BottomScreenController
import jr.brian.faceship.dual.BottomScreenPresentation
import jr.brian.faceship.game.BundleImported
import jr.brian.faceship.home.DiscExtractEffects
import jr.brian.faceship.home.DiscExtractViewModel
import jr.brian.faceship.home.DriverPromptEffects
import jr.brian.faceship.home.DriverPromptIntent
import jr.brian.faceship.home.DriverPromptViewModel
import jr.brian.faceship.home.GameBundleEffects
import jr.brian.faceship.home.GameBundleViewModel
import jr.brian.faceship.home.GameLibraryEffects
import jr.brian.faceship.home.GameLibraryIntent
import jr.brian.faceship.home.GameLibraryViewModel
import jr.brian.faceship.home.HomeEffects
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.loadouts.LoadoutsViewModel
import jr.brian.faceship.safemode.SafeModeIntent
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.settings.ScreenSetting
import jr.brian.faceship.settings.SettingsRepository
import jr.brian.faceship.settings.SettingsIntent
import jr.brian.faceship.settings.SettingsViewModel
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.settings.ThemeSetting
import jr.brian.faceship.themeart.ThemeArtRepository
import jr.brian.faceship.themeart.gameLogoFor
import jr.brian.faceship.themeart.themeArtFor
import jr.brian.faceship.themeart.useGameArt
import jr.brian.faceship.ui.components.LocalGameLogo
import jr.brian.faceship.ui.components.LocalShipPlacement
import jr.brian.faceship.ui.components.ShipPlacement
import jr.brian.faceship.ui.components.releaseThemeArt
import jr.brian.faceship.ui.focus.ActivationFallback
import jr.brian.faceship.ui.focus.LocalActivationFallback
import jr.brian.faceship.ui.system.LocalAvoidCutout
import jr.brian.faceship.ui.system.anyDisplayHasCutout
import jr.brian.faceship.ui.system.keepSystemBarsHidden
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * The launcher. Lives in the main process and never loads the game's libraries. With two screens
 * the bottom one is the control deck and this activity's window is the showcase that follows its
 * tab; L1/R1 switch the tab and Start plays from anywhere on the top screen. One screen (no
 * second display, or the bottom screen turned off): the same deck docks beside the showcase as a
 * rail, or under it in a narrow window, and Select moves the gamepad between them. [deckShowing]
 * picks two screens or one; the window's size picks the one-screen layout.
 */
@AndroidEntryPoint
class HomeActivity : ComponentActivity() {

    private val mods: ModsViewModel by viewModels()
    private val safeMode: SafeModeViewModel by viewModels()
    private val deck: DeckViewModel by viewModels()
    private val settings: SettingsViewModel by viewModels()
    private val loadouts: LoadoutsViewModel by viewModels()
    private val library: GameLibraryViewModel by viewModels()
    private val disc: DiscExtractViewModel by viewModels()
    private val bundle: GameBundleViewModel by viewModels()
    private val driverPrompt: DriverPromptViewModel by viewModels()
    private val cheats: CheatsViewModel by viewModels()

    // Only made once Discover first shows: Browse loads GameBanana's list as it starts.
    private val browse: BrowseViewModel by viewModels()
    private val details: ModDetailsViewModel by viewModels()
    private val activationFallback = ActivationFallback()
    private lateinit var bottomScreen: BottomScreenController

    /** The bottom screen is up; false lays the deck out as a rail on this screen. */
    private var deckShowing by mutableStateOf(false)
    private var railFocus by mutableStateOf(RailFocusState())
    private lateinit var savedTheme: ThemeChoice
    private var savedStarPointer = true
    private var savedAvoidCutout = true

    @Inject lateinit var themeArt: ThemeArtRepository

    @Inject lateinit var settingsRepository: SettingsRepository

    /**
     * False once the game is on its way, so the screens let go of the game's pictures before
     * this activity stops (a stopped activity doesn't recompose). True again when it comes back.
     */
    private var holdThemeArt by mutableStateOf(true)
    private var gameStarting = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        railFocus = restoredRailFocus(savedInstanceState?.getString(KEY_RAIL_PANE)?.let { name -> DeckPane.entries.firstOrNull { it.name == name } })
        enableEdgeToEdge()
        keepSystemBarsHidden()
        savedTheme = ThemeSetting.theme(this)
        savedStarPointer = ThemeSetting.starPointer(this)
        savedAvoidCutout = ScreenSetting.avoidCutout(this)
        setContent {
            setSingletonImageLoaderFactory(GbImages::imageLoader)
            CompositionLocalProvider(LocalActivationFallback provides activationFallback) {
                AppTheme {
                    SystemBarsFollowTheme()
                    Showcase()
                }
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
                    AppTheme { Deck() }
                }
            },
            // Not while stopped (the game or the file picker is up), so the layout doesn't flip
            // behind them; onStart catches up.
            onShowingChanged = { showing ->
                if (showing || lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) deckShowing = showing
            },
            onSecondDisplayChanged = { present -> settings.onIntent(SettingsIntent.SecondScreenPresent(present)) },
        )
        // Read now so a saved Off never shows the bottom screen for a frame; the flow keeps it current.
        bottomScreen.enabled = secondScreenEnabled(ScreenSetting.useSecondScreen(this))
        lifecycle.addObserver(bottomScreen)
        lifecycleScope.launch {
            settings.useSecondScreen.collect { bottomScreen.enabled = secondScreenEnabled(it) }
        }
        // Ahead of the views, so a text field or list never swallows the deck's buttons.
        window.callback = DeckKeyCallback(window.callback, ::onDeckKey)
        if (savedInstanceState == null && BuildConfig.DEV_EXTRAS &&
            intent.getBooleanExtra(EXTRA_AUTOSTART, false)
        ) {
            startGame()
        }
        if (savedInstanceState == null && intent.getBooleanExtra(EXTRA_SET_UP_GAME, false)) {
            mods.onIntent(ModsIntent.OpenSetup)
        }
    }

    /** A bundle replaced the game files and library: the checklist and library import read them again. */
    private fun onBundleChanged(imported: BundleImported?) {
        mods.onIntent(ModsIntent.Refresh)
        library.onIntent(GameLibraryIntent.Check)
        cheats.onIntent(CheatsIntent.GameChanged)
        if (imported != null) {
            mods.onIntent(ModsIntent.GameImported(imported.files, imported.bytes, imported.hdPack))
        }
    }

    /** A new game library or extracted game files: the checklist and the Cheats tab read them again. */
    private fun onGameChanged() {
        mods.onIntent(ModsIntent.Refresh)
        cheats.onIntent(CheatsIntent.GameChanged)
    }

    /** GameActivity found no usable game library and sent the player back here to set it up. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.getBooleanExtra(EXTRA_SET_UP_GAME, false)) {
            mods.onIntent(ModsIntent.Refresh)
            mods.onIntent(ModsIntent.OpenSetup)
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(KEY_RAIL_PANE, railFocus.pane.name)
    }

    override fun onStart() {
        super.onStart()
        settings.onIntent(SettingsIntent.CutoutPresent(anyDisplayHasCutout()))
        deckShowing = bottomScreen.showing
        holdThemeArt = true
        gameStarting = false
    }

    /** Back from the game, Settings reads the driver store again, so a crash with the driver shows there at once. */
    override fun onResume() {
        super.onResume()
        settings.onIntent(SettingsIntent.Resumed)
    }

    override fun onPause() {
        super.onPause()
        if (gameStarting) {
            holdThemeArt = false
            releaseThemeArt(this)
        }
    }

    /** True when [event] was a deck button (L1, R1, Start, Select on one screen), handled on its first down. */
    private fun onDeckKey(event: KeyEvent): Boolean {
        val key = DeckKeys.of(event.keyCode) ?: return false
        if (!key.answeredWith(deckShowing)) return false
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
            when (key) {
                DeckKey.PreviousTab -> deck.onIntent(DeckIntent.Previous)
                DeckKey.NextTab -> deck.onIntent(DeckIntent.Next)
                DeckKey.Play -> mods.onIntent(ModsIntent.Play)
                DeckKey.SwitchPane -> onRailFocusIntent(RailFocusIntent.Switch)
            }
        }
        return true
    }

    /** The checklist is the Loadout's hero; on one screen the gamepad goes to it from the rail. */
    private fun openSetup() {
        deck.onIntent(DeckIntent.Select(DeckTab.Loadout))
        onRailFocusIntent(RailFocusIntent.Back)
    }

    private fun onRailFocusIntent(intent: RailFocusIntent) {
        railFocus = railFocus.reduce(intent)
    }

    private fun secondScreenEnabled(useSecondScreen: Boolean): Boolean =
        ScreenSetting.secondScreenEnabled(useSecondScreen, forcedSingleScreen())

    /** adb: am start -n jr.brian.faceship/.HomeActivity --ez single_screen true */
    private fun forcedSingleScreen(): Boolean =
        BuildConfig.DEV_EXTRAS && intent.getBooleanExtra(GameActivity.EXTRA_SINGLE_SCREEN, false)

    /**
     * [FsTheme] with the player's settings, so a change shows on both screens at once. The theme
     * starts from [savedTheme] (and the Star Pointer from [savedStarPointer], the cutout choice
     * from [savedAvoidCutout]) so the first frame is already in it. The game card's logo
     * ([LocalGameLogo]) shows in every theme.
     */
    @Composable
    private fun AppTheme(content: @Composable () -> Unit) {
        val settingsState by settings.state.collectAsStateWithLifecycle()
        val theme by settings.theme.collectAsStateWithLifecycle(initialValue = savedTheme)
        val artState by themeArt.state.collectAsStateWithLifecycle()
        val gameArtOn by remember { settingsRepository.settings.map(::useGameArt) }
            .collectAsStateWithLifecycle(initialValue = false)
        val starPointer by remember { settingsRepository.settings.map { it.starPointer } }
            .collectAsStateWithLifecycle(initialValue = savedStarPointer)
        val avoidCutout by settings.avoidCutout.collectAsStateWithLifecycle(initialValue = savedAvoidCutout)
        val art = if (holdThemeArt) themeArtFor(theme, gameArtOn, artState) else null
        val logo = if (holdThemeArt) gameLogoFor(gameArtOn, artState) else null
        FsTheme(
            theme = theme,
            animateStars = settingsState.animateStars,
            themeArt = art,
            starPointer = starPointer,
        ) {
            CompositionLocalProvider(
                LocalGameLogo provides logo,
                LocalAvoidCutout provides avoidCutout,
                content = content,
            )
        }
    }

    /** Light or dark system bar icons to match the theme (OLED stays dark in the system's light mode). */
    @Composable
    private fun SystemBarsFollowTheme() {
        val colors = FsTheme.colors
        LaunchedEffect(colors) {
            val dark = colors.isDark
            // Three-button navigation keeps a scrim, as enableEdgeToEdge's default does, in the theme's ground.
            val scrim = colors.background.copy(alpha = NAV_SCRIM_ALPHA).toArgb()
            enableEdgeToEdge(
                statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { dark },
                navigationBarStyle = SystemBarStyle.auto(scrim, scrim) { dark },
            )
        }
    }

    /** The top screen's ship goes where the player drags it, saved with the settings. */
    @Composable
    private fun ShipPlacementProvider(content: @Composable () -> Unit) {
        val settingsState by settings.state.collectAsStateWithLifecycle()
        val position = settingsState.shipPosition
        val size = settingsState.shipSize
        val placement = remember(position, size) {
            ShipPlacement(
                position = position?.let { Offset(it.x, it.y) },
                size = size,
                onMoved = { settings.onIntent(SettingsIntent.MoveShip(it.x, it.y)) },
            )
        }
        CompositionLocalProvider(LocalShipPlacement provides placement, content = content)
    }

    @Composable
    private fun Showcase() = ShipPlacementProvider {
        val deckState by deck.state.collectAsStateWithLifecycle()
        val toLoadout = { deck.onIntent(DeckIntent.Select(DeckTab.Loadout)) }
        HomeEffects(
            viewModel = mods,
            safeMode = safeMode,
            onPlay = { noMods -> driverPrompt.onIntent(DriverPromptIntent.Play(noMods)) },
            onImported = toLoadout,
            onOpenSetup = ::openSetup,
            refreshKey = deckState.tab,
        )
        DriverPromptEffects(viewModel = driverPrompt, onStartGame = ::startGame)
        GameLibraryEffects(library = library, onChanged = ::onGameChanged)
        DiscExtractEffects(disc = disc, onExtracted = ::onGameChanged)
        GameBundleEffects(bundle = bundle, onChanged = ::onBundleChanged)
        CheatsEffects(effects = cheats.effects, onIntent = cheats::onIntent)
        // Game files copied over land through the checklist's watch, seen here as the setup changing.
        LaunchedEffect(mods, cheats) {
            mods.state
                .map { it.setup.gameFiles.present to it.setup.library }
                .distinctUntilChanged()
                .collect { cheats.onIntent(CheatsIntent.GameChanged) }
        }
        if (deckShowing) {
            TabShowcase(tab = deckState.tab, onBackToLoadout = toLoadout)
        } else {
            val loadoutsState by loadouts.state.collectAsStateWithLifecycle()
            SingleScreenLayout(
                focus = railFocus,
                onFocusIntent = ::onRailFocusIntent,
                tab = deckState.tab,
                keyboardOpen = deckKeyboardOpen(deckState.tab, naming = loadoutsState.naming, typing = deckState.typing),
                showcase = { TabShowcase(tab = deckState.tab, onBackToLoadout = toLoadout) },
                deck = { form -> Deck(form) },
            )
        }
    }

    @Composable
    private fun Deck(form: DeckForm = DeckForm.Screen) {
        val deckState by deck.state.collectAsStateWithLifecycle()
        val modsState by mods.state.collectAsStateWithLifecycle()
        ControlDeckRoute(
            deck = deck,
            mods = mods,
            settings = settings,
            safeMode = safeMode,
            loadouts = loadouts,
            cheats = cheats,
            discover = { modifier ->
                DiscoverDeckRoute(
                    browse = browse,
                    details = details,
                    onModsIntent = mods::onIntent,
                    typing = deckState.typing,
                    onTypingChange = { deck.onIntent(DeckIntent.Typing(it)) },
                    modifier = modifier,
                    rail = form.oneScreen,
                    setupNeeded = modsState.setupNeeded,
                )
            },
            form = form,
        )
    }

    @Composable
    private fun TabShowcase(tab: DeckTab, onBackToLoadout: () -> Unit) {
        TopShowcase(
            tab = tab,
            onBackToLoadout = onBackToLoadout,
            loadout = {
                LoadoutShowcaseRoute(
                    mods = mods,
                    safeMode = safeMode,
                    settings = settings,
                    deckShowing = deckShowing,
                    library = library,
                    disc = disc,
                    bundle = bundle,
                    onMods = { deck.onIntent(DeckIntent.Select(DeckTab.Discover)) },
                )
            },
            discover = {
                val modsState by mods.state.collectAsStateWithLifecycle()
                BrowseRoute(
                    browse = browse,
                    details = details,
                    twoScreens = deckShowing,
                    onModsIntent = mods::onIntent,
                    setupNeeded = modsState.setupNeeded,
                )
            },
            cheats = {
                val cheatsState by cheats.state.collectAsStateWithLifecycle()
                CheatsShowcase(state = cheatsState, onIntent = cheats::onIntent)
            },
            settings = {
                val settingsState by settings.state.collectAsStateWithLifecycle()
                SettingsShowcase(state = settingsState, onIntent = settings::onIntent, effects = settings.effects)
            },
        )
    }

    /**
     * With [noMods], this run only skips the mods (safe mode after a crash); with
     * [systemDriverOnce], it uses the system's Vulkan driver (the player's answer after a driver crash).
     */
    private fun startGame(noMods: Boolean = false, systemDriverOnce: Boolean = false) {
        val game = Intent(this, GameActivity::class.java)
        if (noMods) game.putExtra(GameActivity.EXTRA_NO_MODS, true)
        if (systemDriverOnce) game.putExtra(GameActivity.EXTRA_SYSTEM_DRIVER_ONCE, true)
        if (forcedSingleScreen()) game.putExtra(GameActivity.EXTRA_SINGLE_SCREEN, true)
        if (BuildConfig.DEV_EXTRAS) {
            DEV_STRING_EXTRAS.forEach { key ->
                intent.getStringExtra(key)?.let { game.putExtra(key, it) }
            }
        }
        safeMode.onIntent(SafeModeIntent.Launching)
        gameStarting = true
        startActivity(game)
    }

    companion object {
        /** From GameActivity when the game library can't be used: open the setup checklist. */
        const val EXTRA_SET_UP_GAME = "set_up_game"

        private const val TAG = "HomeActivity"
        private const val KEY_RAIL_PANE = "rail_pane"
        private const val NAV_SCRIM_ALPHA = 0.9f

        /** adb: am start -n jr.brian.faceship/.HomeActivity --ez autostart true */
        private const val EXTRA_AUTOSTART = "autostart"

        /** Read by GameActivity: extra game options and the driver choice. */
        private val DEV_STRING_EXTRAS = listOf("args", "driver")
    }
}
