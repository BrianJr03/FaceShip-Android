package jr.brian.faceship.browse

import jr.brian.faceship.home.FakeModRepository
import jr.brian.faceship.mods.GbArchiveFormat
import jr.brian.faceship.mods.GbFile
import jr.brian.faceship.mods.GbFileBlocker
import jr.brian.faceship.mods.GbFileContents
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

/** The deck's Install offers a mod's main file, not the first one GameBanana lists. */
@OptIn(ExperimentalCoroutinesApi::class)
class MainFileCardTest {

    private val dispatcher = StandardTestDispatcher()
    private val repository = FakeGameBananaRepository()

    @Before
    fun setUp() = Dispatchers.setMain(dispatcher)

    @After
    fun tearDown() = Dispatchers.resetMain()

    private fun file(id: Long, format: GbArchiveFormat, downloads: Long, size: Long, blocker: GbFileBlocker? = null) =
        GbFile(id, "file$id", size, "", format, "", downloads, installable = blocker == null, blocker = blocker)

    /** Like Super Mario Spectral: a cancelled build listed before the full one. */
    private val cancelled = file(1, GbArchiveFormat.RAR, downloads = 687, size = 88_059_128)
    private val full = file(2, GbArchiveFormat.ZIP, downloads = 2257, size = 439_261_036)

    private fun cardOf(vararg files: GbFile, contents: Map<Long, GbFileContents> = emptyMap()): DeckCard {
        val mod = FakeGameBananaRepository.mod(1)
        val page = FakeGameBananaRepository.detailsOf(1).copy(files = files.toList())
        return ModDetailsUiState(focused = mod, focusedDetails = page, contents = contents).deckCard
    }

    @Test
    fun `the card offers the most downloaded file`() {
        val card = cardOf(cancelled, full) as DeckCard.Ready

        assertEquals(full.id, card.file.id)
    }

    @Test
    fun `the next ranked file is offered when the main one is no Riivolution mod`() {
        val third = file(3, GbArchiveFormat.ZIP, downloads = 10, size = 1)
        val card = cardOf(third, cancelled, full, contents = mapOf(full.id to GbFileContents.NotRiivolution))

        assertEquals(cancelled.id, (card as DeckCard.Ready).file.id)
    }

    @Test
    fun `no Riivolution mod in any shows the main file`() {
        val lists = mapOf(cancelled.id to GbFileContents.NotRiivolution, full.id to GbFileContents.NotRiivolution)

        assertEquals(full.id, (cardOf(cancelled, full, contents = lists) as DeckCard.NotRiivolution).file.id)
    }

    @Test
    fun `with no file that installs the main file's blocker shows`() {
        val old = file(1, GbArchiveFormat.ZIP, downloads = 3, size = 1, blocker = GbFileBlocker.ARCHIVED)
        val popular = file(2, GbArchiveFormat.ZIP, downloads = 9, size = 1, blocker = GbFileBlocker.NOT_CLEAN)

        assertEquals(popular, (cardOf(old, popular) as DeckCard.Blocked).file)
    }

    @Test
    fun `the files checked are the ranked top ones`() = runTest(dispatcher) {
        repository.files = (1L..6L).map { file(it, GbArchiveFormat.ZIP, downloads = it, size = 1) }
        val vm = ModDetailsViewModel(repository, FakeModRepository(), network = { true })
        vm.onIntent(ModDetailsIntent.Focus(FakeGameBananaRepository.mod(1)))
        advanceUntilIdle()

        assertEquals(listOf(6L, 5L, 4L, 3L), repository.contentsAsked)
        assertEquals(6L, (vm.state.value.deckCard as DeckCard.Ready).file.id)
    }
}
