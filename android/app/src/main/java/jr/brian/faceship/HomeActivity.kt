package jr.brian.faceship

import android.content.Intent
import android.os.Bundle
import android.util.Log
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.CompositionLocalProvider
import dagger.hilt.android.AndroidEntryPoint
import jr.brian.faceship.browse.BrowseActivity
import jr.brian.faceship.dual.BottomScreenController
import jr.brian.faceship.dual.BottomScreenPresentation
import jr.brian.faceship.dual.BottomScreenRoute
import jr.brian.faceship.home.HomeRoute
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.ui.focus.ActivationFallback
import jr.brian.faceship.ui.focus.LocalActivationFallback
import jr.brian.faceship.ui.theme.FsTheme

/** The launcher. Lives in the main process and never loads the game's libraries. */
@AndroidEntryPoint
class HomeActivity : ComponentActivity() {

    private val mods: ModsViewModel by viewModels()
    private val safeMode: SafeModeViewModel by viewModels()
    private val activationFallback = ActivationFallback()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            CompositionLocalProvider(LocalActivationFallback provides activationFallback) {
                FsTheme {
                    HomeRoute(
                        viewModel = mods,
                        safeMode = safeMode,
                        onPlay = ::startGame,
                        onBrowse = ::openBrowse,
                    )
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
        lifecycle.addObserver(
            BottomScreenController(this) { display ->
                BottomScreenPresentation(this, display) {
                    FsTheme { BottomScreenRoute(viewModel = mods, onBrowse = ::openBrowse) }
                }
            },
        )
        if (savedInstanceState == null && BuildConfig.DEV_EXTRAS &&
            intent.getBooleanExtra(EXTRA_AUTOSTART, false)
        ) {
            startGame()
        }
    }

    /** From this activity, so GameBanana opens on the top screen even after a bottom screen tap. */
    private fun openBrowse() {
        startActivity(Intent(this, BrowseActivity::class.java))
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
