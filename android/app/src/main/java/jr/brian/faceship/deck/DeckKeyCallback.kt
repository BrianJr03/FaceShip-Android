package jr.brian.faceship.deck

import android.view.KeyEvent
import android.view.Window

/** The activity's [base] window callback, with [onKey] offered every key before the views see it. */
class DeckKeyCallback(
    private val base: Window.Callback,
    private val onKey: (KeyEvent) -> Boolean,
) : Window.Callback by base {

    override fun dispatchKeyEvent(event: KeyEvent): Boolean = onKey(event) || base.dispatchKeyEvent(event)
}
