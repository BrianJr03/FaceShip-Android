package jr.brian.faceship.ui

import android.util.Log
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R

private const val TAG = "FaceShip"

/**
 * The failure's own message for the UI, or null when it has none. Such a failure is logged
 * instead: its class name is all it has, and R8 renames that in release builds.
 */
internal fun Throwable.userReason(): String? =
    message?.takeIf { it.isNotBlank() } ?: run {
        Log.w(TAG, "failure without a message", this)
        null
    }

/** [reason] from [userReason], or a plain "something went wrong" where there is none. */
@Composable
fun failureReasonText(reason: String?): String = reason ?: stringResource(R.string.error_reason_unknown)
