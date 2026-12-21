package jr.brian.faceship

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import dagger.hilt.android.AndroidEntryPoint
import jr.brian.faceship.home.HomeScreen
import jr.brian.faceship.ui.theme.FsTheme

/** The launcher. Lives in the main process and never loads the game's libraries. */
@AndroidEntryPoint
class HomeActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            FsTheme {
                HomeScreen(onPlay = ::startGame)
            }
        }
        if (savedInstanceState == null && BuildConfig.DEV_EXTRAS &&
            intent.getBooleanExtra(EXTRA_AUTOSTART, false)
        ) {
            startGame()
        }
    }

    private fun startGame() {
        val game = Intent(this, GameActivity::class.java)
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
