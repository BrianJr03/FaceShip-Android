@file:JvmName("Immersive")

package jr.brian.faceship.ui.system

import android.app.Dialog
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.mandatorySystemGestures
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner

/**
 * Hides the status and navigation bars of this window; a swipe in from the edge shows them for a
 * moment. Only the window that has focus on its display decides the bars there, so a window that
 * never takes focus (the bottom screen's) asks, but the system may leave its bars showing.
 */
fun Window.hideSystemBars() {
    WindowCompat.getInsetsController(this, decorView).apply {
        systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        hide(WindowInsetsCompat.Type.systemBars())
    }
}

/**
 * [hideSystemBars] now and each time this window gets focus back: a dialog, the shade or another
 * app taking focus can bring the bars back.
 */
fun Window.keepSystemBarsHidden() {
    hideSystemBars()
    decorView.viewTreeObserver.addOnWindowFocusChangeListener { hasFocus ->
        if (hasFocus) hideSystemBars()
    }
}

/** [keepSystemBarsHidden] for the activity's window, also on every resume. */
fun ComponentActivity.keepSystemBarsHidden() {
    window.keepSystemBarsHidden()
    lifecycle.addObserver(
        object : DefaultLifecycleObserver {
            override fun onResume(owner: LifecycleOwner) = window.hideSystemBars()
        },
    )
}

/** A dialog or presentation drawn to its window's edges, with the bars hidden as far as it can. */
fun Dialog.fullScreenWithoutBars() {
    val window = checkNotNull(window)
    WindowCompat.setDecorFitsSystemWindows(window, false)
    window.keepSystemBarsHidden()
}

/**
 * Inside a Compose `Dialog`: its own window would otherwise bring the bars back while it shows.
 * A no-op outside a dialog (previews).
 */
@Composable
fun DialogSystemBarsHidden() {
    val view = LocalView.current
    DisposableEffect(view) {
        (view.parent as? DialogWindowProvider)?.window?.keepSystemBarsHidden()
        onDispose { }
    }
}

/**
 * [WindowInsets.safeDrawing] plus the bottom edge's system swipe zone, which stays when the bars
 * are hidden: for a screen whose buttons sit at its very bottom, so a swipe up never lands on one.
 */
val WindowInsets.Companion.safeDrawingAboveGestures: WindowInsets
    @Composable get() = safeDrawing.union(mandatorySystemGestures.only(WindowInsetsSides.Bottom))
