@file:JvmName("Cutout")

package jr.brian.faceship.ui.system

import android.app.Activity
import android.content.Context
import android.hardware.display.DisplayManager
import android.view.View
import android.view.Window
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.runtime.NonRestartableComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/** The player's "Avoid camera cutout": content keeps clear of the display's camera hole. */
val LocalAvoidCutout = staticCompositionLocalOf { true }

/**
 * The window edges content under here reaches. A half of a window split top and bottom has only
 * three: the top half leaves out the bottom, so it gets no padding for a bar or camera hole that
 * is on the other half.
 */
val LocalSafeDrawingSides = staticCompositionLocalOf { WindowInsetsSides.Horizontal + WindowInsetsSides.Vertical }

/**
 * [WindowInsets.safeDrawing], less the camera cutout when [LocalAvoidCutout] is off, on the
 * [LocalSafeDrawingSides] only. Every screen pads by this instead of safeDrawing, so the choice
 * applies everywhere at once.
 */
val WindowInsets.Companion.fsSafeDrawing: WindowInsets
    @Composable
    @NonRestartableComposable
    get() = (if (LocalAvoidCutout.current) safeDrawing else systemBars.union(ime)).only(LocalSafeDrawingSides.current)

/** Any of the device's displays has a camera cutout (the AYN Thor's have none). */
fun Context.anyDisplayHasCutout(): Boolean =
    getSystemService(DisplayManager::class.java)?.displays.orEmpty().any { it.cutout != null }

/**
 * Pads the activity's content by the camera cutout, so SDL's surface comes out smaller and the
 * window's black background fills the band. The window itself still reaches into the cutout: SDL
 * asks for that, and from Android 15 the system lays activities out there anyway. Views inside see
 * the insets without the cutout.
 */
fun Activity.keepContentClearOfCutout() {
    val content = window.findViewById<View>(Window.ID_ANDROID_CONTENT) ?: return
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
        val cutout = insets.getInsets(WindowInsetsCompat.Type.displayCutout())
        view.setPadding(cutout.left, cutout.top, cutout.right, cutout.bottom)
        insets.inset(cutout)
    }
    ViewCompat.requestApplyInsets(content)
}
