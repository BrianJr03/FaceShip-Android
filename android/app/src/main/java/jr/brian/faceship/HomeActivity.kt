package jr.brian.faceship

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import dagger.hilt.android.AndroidEntryPoint
import jr.brian.faceship.dual.BottomScreenController
import jr.brian.faceship.dual.BottomScreenRoute
import jr.brian.faceship.home.HomeRoute
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.safemode.SafeModeViewModel
import jr.brian.faceship.ui.theme.FsTheme

/** The launcher. Lives in the main process and never loads the game's libraries. */
@AndroidEntryPoint
class HomeActivity : ComponentActivity() {

    private val mods: ModsViewModel by viewModels()
    private val safeMode: SafeModeViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            FsTheme {
                HomeRoute(viewModel = mods, safeMode = safeMode, onPlay = ::startGame)
            }
        }
        lifecycle.addObserver(
            BottomScreenController(this) {
                FsTheme { BottomScreenRoute(viewModel = mods) }
            },
        )
        if (savedInstanceState == null && BuildConfig.DEV_EXTRAS &&
            intent.getBooleanExtra(EXTRA_AUTOSTART, false)
        ) {
            startGame()
        }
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
        /** adb: am start -n jr.brian.faceship/.HomeActivity --ez autostart true */
        const val EXTRA_AUTOSTART = "autostart"

        /** Read by GameActivity: extra game options and the driver choice. */
        val DEV_STRING_EXTRAS = listOf("args", "driver")
    }
}
