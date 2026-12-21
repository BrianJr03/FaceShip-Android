package jr.brian.faceship.home

import jr.brian.faceship.safemode.Clock
import jr.brian.faceship.safemode.CrashFile
import jr.brian.faceship.safemode.CrashReport
import jr.brian.faceship.safemode.CrashSource
import jr.brian.faceship.safemode.ProcessExit
import jr.brian.faceship.safemode.SafeModeStore

class FakeSafeModeStore(
    var launch: Long? = null,
    var lastMod: String? = null,
) : SafeModeStore {
    override suspend fun lastLaunch(): Long? = launch

    override suspend fun setLastLaunch(millis: Long?) {
        launch = millis
    }

    override suspend fun lastEnabledMod(): String? = lastMod

    override suspend fun setLastEnabledMod(name: String) {
        lastMod = name
    }
}

class FakeCrashSource(
    var reports: List<CrashFile> = emptyList(),
    var exits: List<ProcessExit> = emptyList(),
    var texts: Map<String, String> = emptyMap(),
) : CrashSource {
    override val gameProcess: String = GAME_PROCESS

    override suspend fun reports(): List<CrashFile> = reports

    override suspend fun read(name: String): Result<CrashReport> =
        texts[name]?.let { Result.success(CrashReport(name, it, cut = false)) }
            ?: Result.failure(IllegalStateException("no such file"))

    override suspend fun exits(): List<ProcessExit> = exits

    companion object {
        const val GAME_PROCESS = "jr.brian.faceship:game"
    }
}

class FakeClock(var now: Long = 0L) : Clock {
    override fun nowMillis(): Long = now
}
