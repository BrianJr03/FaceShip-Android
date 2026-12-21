package jr.brian.faceship.ingame

import android.app.Activity
import android.app.Dialog
import android.os.Bundle
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import jr.brian.faceship.R

/**
 * The [PauseOverlay]'s window, over the game on its own screen. Taking window focus is what
 * pauses the game: SDL pauses its native thread when its window loses focus (outside multi-window)
 * and resumes it when this closes, the same as for the notification shade. It also gets the
 * gamepad while it shows, since the game's view no longer has focus. Back is handled by the
 * overlay (B backs out of a question first), so the dialog itself is not cancelable.
 */
class PauseOverlayDialog(
    activity: Activity,
    private val content: @Composable () -> Unit,
) : Dialog(activity, R.style.Theme_FaceShip_Game) {

    private val owner = PresentationOwner()

    init {
        setCancelable(false)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val window = checkNotNull(window)
        window.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        window.setDecorFitsSystemWindows(false)
        window.insetsController?.apply {
            hide(WindowInsets.Type.systemBars())
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
        window.decorView.apply {
            setViewTreeLifecycleOwner(owner)
            setViewTreeViewModelStoreOwner(owner)
            setViewTreeSavedStateRegistryOwner(owner)
        }
        setContentView(ComposeView(context).apply { setContent(content) })
    }

    override fun onStart() {
        super.onStart()
        owner.resume()
    }

    override fun onStop() {
        owner.destroy()
        super.onStop()
    }
}
