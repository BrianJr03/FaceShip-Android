package jr.brian.faceship.settings

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PrefsSettingsRepositoryTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()

    private fun repository() = PrefsSettingsRepository(lazyOf(prefs), dispatcher)

    @Test
    fun `stars animate by default`() = runTest(dispatcher) {
        assertEquals(AppSettings(animateStars = true), repository().settings.first())
    }

    @Test
    fun `a saved choice survives a new repository`() = runTest(dispatcher) {
        assertTrue(repository().setAnimateStars(false).isSuccess)

        assertEquals(AppSettings(animateStars = false), repository().settings.first())
    }

    @Test
    fun `collectors hear a change at once`() = runTest(dispatcher) {
        val repository = repository()
        val seen = mutableListOf<AppSettings>()
        val collecting = launch { repository.settings.toList(seen) }

        repository.setAnimateStars(false)
        repository.setAnimateStars(true)
        collecting.cancel()

        assertEquals(listOf(true, false, true), seen.map { it.animateStars })
    }

    @Test
    fun `a failed save is a failure and keeps the old value`() = runTest(dispatcher) {
        prefs.failCommits = true
        val repository = repository()

        assertTrue(repository.setAnimateStars(false).isFailure)
        assertEquals(AppSettings(animateStars = true), repository.settings.first())
    }
}
