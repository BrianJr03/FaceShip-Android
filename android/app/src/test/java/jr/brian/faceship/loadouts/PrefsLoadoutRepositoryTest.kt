package jr.brian.faceship.loadouts

import jr.brian.faceship.settings.FakeSharedPreferences
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PrefsLoadoutRepositoryTest {

    private val dispatcher = UnconfinedTestDispatcher()
    private val prefs = FakeSharedPreferences()
    private var ids = 0

    private fun repository() = PrefsLoadoutRepository(lazyOf(prefs), dispatcher) { "id${++ids}" }

    @Test
    fun `starts with no loadouts`() = runTest(dispatcher) {
        assertEquals(SavedLoadouts(), repository().saved.first())
    }

    @Test
    fun `a saved loadout survives a new repository and becomes active`() = runTest(dispatcher) {
        val made = repository().create("  Speedrun  ", listOf("b", "a", "b")).getOrThrow()

        val saved = repository().saved.first()
        assertEquals(listOf(Loadout("id1", "Speedrun", listOf("b", "a"))), saved.loadouts)
        assertEquals(made.id, saved.activeId)
    }

    @Test
    fun `a blank name or a taken one is refused`() = runTest(dispatcher) {
        val repository = repository()
        repository.create("Speedrun", emptyList())

        assertTrue(repository.create("   ", emptyList()).isFailure)
        val taken = repository.create("speedrun", emptyList()).exceptionOrNull()
        assertTrue(taken is LoadoutNameTakenException)
        assertEquals(1, repository.saved.first().loadouts.size)
    }

    @Test
    fun `rename keeps the mods and may change only the case`() = runTest(dispatcher) {
        val repository = repository()
        val made = repository.create("speedrun", listOf("a")).getOrThrow()

        assertTrue(repository.rename(made.id, "Speedrun").isSuccess)

        assertEquals(listOf(Loadout(made.id, "Speedrun", listOf("a"))), repository.saved.first().loadouts)
        assertTrue(repository.rename("nope", "x").isFailure)
    }

    @Test
    fun `deleting the active loadout clears it`() = runTest(dispatcher) {
        val repository = repository()
        val first = repository.create("One", listOf("a")).getOrThrow()
        val second = repository.create("Two", listOf("b")).getOrThrow()

        assertTrue(repository.delete(second.id).isSuccess)

        val saved = repository.saved.first()
        assertEquals(listOf(first), saved.loadouts)
        assertNull(saved.activeId)
        assertTrue(repository.setActive(first.id).isSuccess)
        assertEquals(first.id, repository.saved.first().activeId)
    }

    @Test
    fun `unreadable data reads as none`() = runTest(dispatcher) {
        prefs.edit().putString(PrefsLoadoutRepository.KEY_DATA, "{not json").commit()

        assertEquals(SavedLoadouts(), repository().saved.first())
    }

    @Test
    fun `a failed write reports failure`() = runTest(dispatcher) {
        prefs.failCommits = true

        assertTrue(repository().create("One", emptyList()).isFailure)
    }
}
