package jr.brian.faceship.drivers

/** Exit records held in memory, newest first as the system gives them. */
class FakeGameExitSource(override val gameProcess: String = GAME_PROCESS) : GameExitSource {

    val records = mutableListOf<GameExit>()

    override fun exits(): List<GameExit> = records.sortedByDescending { it.atMillis }

    companion object {
        const val GAME_PROCESS = "jr.brian.faceship:game"
    }
}
