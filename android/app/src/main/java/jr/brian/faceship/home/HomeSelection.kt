package jr.brian.faceship.home

import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged

/** Tells the bottom screen what to describe when this row (or a control in it) gains focus. */
fun Modifier.selectOnFocus(mod: String?, onIntent: (ModsIntent) -> Unit): Modifier =
    onFocusChanged { if (it.hasFocus) onIntent(ModsIntent.SelectMod(mod)) }
