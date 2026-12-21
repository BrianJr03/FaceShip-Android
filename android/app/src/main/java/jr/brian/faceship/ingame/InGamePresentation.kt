package jr.brian.faceship.ingame

import android.app.Presentation
import android.content.Context
import android.os.Bundle
import android.view.Display
import android.view.WindowManager
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.ComposeView
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import jr.brian.faceship.ui.system.fullScreenWithoutBars

/**
 * [content] on the bottom display while the game runs, owned by the game's activity. Touch only:
 * the window never takes focus, so SDL keeps the gamepad and the top screen keeps input focus.
 * A system Back that still lands here goes to [onBack] instead of closing this screen.
 */
class InGamePresentation(
    context: Context,
    display: Display,
    onBack: () -> Unit,
    private val content: @Composable () -> Unit,
) : Presentation(context, display) {

    private val owner = PresentationOwner()
    private val backCallback = OnBackInvokedCallback { onBack() }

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
        // Over the dialog's own default, which would cancel (close) this screen.
        onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, backCallback)
        owner.resume()
    }

    override fun onStop() {
        onBackInvokedDispatcher.unregisterOnBackInvokedCallback(backCallback)
        owner.destroy()
        super.onStop()
    }
}
