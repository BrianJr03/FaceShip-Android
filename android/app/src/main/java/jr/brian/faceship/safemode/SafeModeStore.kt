package jr.brian.faceship.safemode

/** What safe mode remembers between runs: when Play last started the game, and the last mod turned on. */
interface SafeModeStore {
    suspend fun lastLaunch(): Long?

    /** Null forgets it, so no crash shows until the next launch. */
    suspend fun setLastLaunch(millis: Long?)

    suspend fun lastEnabledMod(): String?

    suspend fun setLastEnabledMod(name: String)
}

fun interface Clock {
    fun nowMillis(): Long
}
