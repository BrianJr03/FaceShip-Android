package jr.brian.faceship.ingame

import java.util.Locale

private const val MILLIS_PER_SECOND = 1000L
private const val SECONDS_PER_MINUTE = 60L
private const val SECONDS_PER_HOUR = 3600L

/** Time played this run: it counts only between [resume] and [pause] (the game on screen). */
class PlayClock(private val now: () -> Long) {
    private var counted = 0L
    private var since: Long? = null

    fun resume() {
        if (since == null) since = now()
    }

    fun pause() {
        since?.let { counted += (now() - it).coerceAtLeast(0L) }
        since = null
    }

    fun elapsedMillis(): Long = counted + (since?.let { (now() - it).coerceAtLeast(0L) } ?: 0L)
}

/** [millis] as whole hours, minutes and seconds. */
data class PlayTime(val hours: Long, val minutes: Long, val seconds: Long) {
    companion object {
        fun of(millis: Long): PlayTime {
            val total = millis.coerceAtLeast(0L) / MILLIS_PER_SECOND
            return PlayTime(
                hours = total / SECONDS_PER_HOUR,
                minutes = total % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
                seconds = total % SECONDS_PER_MINUTE,
            )
        }
    }
}

/**
 * [millis] as mm:ss under an hour, else h:mm:ss, with the [minutesPattern] (minutes, seconds) and
 * [hoursPattern] (hours, minutes, seconds) string resources.
 */
fun formatPlayTime(
    millis: Long,
    minutesPattern: String,
    hoursPattern: String,
    locale: Locale = Locale.getDefault(),
): String {
    val time = PlayTime.of(millis)
    return if (time.hours > 0) {
        String.format(locale, hoursPattern, time.hours, time.minutes, time.seconds)
    } else {
        String.format(locale, minutesPattern, time.minutes, time.seconds)
    }
}
