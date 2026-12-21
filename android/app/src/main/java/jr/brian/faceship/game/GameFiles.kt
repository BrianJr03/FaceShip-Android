package jr.brian.faceship.game

/** The files the player extracted from their own disc, which the game needs to start. */
interface GameFiles {
    suspend fun present(): Boolean
}
