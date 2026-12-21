package jr.brian.faceship.ingame

import android.app.Presentation
import android.content.Context
import android.os.Bundle
import android.view.Display
import android.view.WindowManager
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import jr.brian.faceship.ui.system.fullScreenWithoutBars

/**
 * [content] on the bottom display while the game runs, owned by the game's activity. Touch only:
 * the window never takes focus, so SDL keeps the gamepad and the top screen keeps input focus.
 */
class InGamePresentation(
    context: Context,
    display: Display,
    private val content: @Composable () -> Unit,
) : Presentation(context, display) {

    private val owner = PresentationOwner()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val window = checkNotNull(window)
        window.addFlags(WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE)
        fullScreenWithoutBars()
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
