package jr.brian.faceship.touch

import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * DEVELOPMENT ONLY (T101 spike, DEV_EXTRAS builds): proves the virtual pad reaches the game.
 * `adb shell am start -n jr.brian.faceship/.HomeActivity --ez autostart true --es touch_pad_test 30`
 * attaches the pad once the game's SDL gamepads are up, then 30 s later presses SOUTH (A with
 * the default bindings) for [PRESS_MS]. `--es touch_pad_test 30,south+east` presses those buttons
 * together. Remove once T102's touch controls exist.
 */
class TouchPadProbe(private val pad: TouchPad, private val plan: Plan) {

    data class Plan(val afterMillis: Long, val buttons: List<TouchPadButton>)

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    fun start() {
        scope.launch { run() }
    }

    /** Stops the probe and detaches the pad. */
    fun stop() {
        scope.cancel()
        pad.detach()
    }

    private suspend fun run() {
        if (!attachWhenReady(pad)) {
            Log.w(TAG, "probe: the virtual gamepad never attached")
            return
        }
        delay(plan.afterMillis)
        plan.buttons.forEach { pad.setButton(it, true) }
        delay(PRESS_MS)
        plan.buttons.forEach { pad.setButton(it, false) }
    }

    companion object {
        const val EXTRA = "touch_pad_test"
        const val PRESS_MS = 200L
        private const val TAG = "FaceShipTouch"
        private const val MILLIS_PER_SECOND = 1000L

        /** Started when [spec] (the [EXTRA] extra) asks for it; null otherwise. Callers check DEV_EXTRAS. */
        @JvmStatic
        fun startIfAsked(spec: String?): TouchPadProbe? {
            val plan = parse(spec) ?: return null
            Log.i(TAG, "probe: $plan")
            return TouchPadProbe(LoggingTouchPad(SdlTouchPad), plan).also { it.start() }
        }

        /** `seconds[,button+button]`, button names as [TouchPadButton] in any case; null when malformed. */
        fun parse(spec: String?): Plan? {
            val parts = spec?.trim()?.split(',', limit = 2) ?: return null
            val seconds = parts[0].trim().toLongOrNull()?.takeIf { it >= 0 } ?: return null
            val names = parts.getOrNull(1)?.split('+')?.map { it.trim() }?.filter { it.isNotEmpty() }
            val buttons = if (names.isNullOrEmpty()) {
                listOf(TouchPadButton.SOUTH)
            } else {
                names.map { name -> TouchPadButton.entries.firstOrNull { it.name.equals(name, ignoreCase = true) } ?: return null }
            }
            return Plan(seconds * MILLIS_PER_SECOND, buttons)
        }
    }
}

private const val ATTACH_RETRY_MS = 500L
private const val ATTACH_TRIES = 240

/** Attaches [pad], asking again while the game hasn't started SDL's gamepads (two minutes at most). */
suspend fun attachWhenReady(pad: TouchPad): Boolean {
    repeat(ATTACH_TRIES) {
        when (pad.attach()) {
            is TouchPadAttach.Attached -> return true
            TouchPadAttach.Failed -> return false
            TouchPadAttach.NotYet -> delay(ATTACH_RETRY_MS)
        }
    }
    return false
}
