package jr.brian.faceship.dual

import android.app.Presentation
import android.os.Bundle
import android.view.Display
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.setViewTreeOnBackPressedDispatcherOwner
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import jr.brian.faceship.R
import jr.brian.faceship.ui.system.fullScreenWithoutBars

/**
 * [content] on the bottom display, owned by [activity] (no overlay permission). Touch only: the
 * window never takes focus, so the gamepad stays on the top screen and a tap here does not move
 * input focus to this display.
 */
class BottomScreenPresentation(
    private val activity: ComponentActivity,
    display: Display,
    private val content: @Composable () -> Unit,
) : Presentation(activity, display) {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val window = checkNotNull(window)
        window.addFlags(WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE)
        fullScreenWithoutBars()
        window.decorView.apply {
            setViewTreeLifecycleOwner(activity)
            setViewTreeViewModelStoreOwner(activity)
            setViewTreeSavedStateRegistryOwner(activity)
            // Back only reaches the activity (this window never takes focus), so BackHandlers here use its dispatcher.
            setViewTreeOnBackPressedDispatcherOwner(activity)
        }
        setContentView(
            ComposeView(context).apply {
                // Its own id: the activity's ComposeView already saves state under the default one.
                id = R.id.bottom_screen
                setContent(content)
            },
        )
    }
}
