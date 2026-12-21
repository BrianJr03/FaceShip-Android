package jr.brian.faceship.mods

import jr.brian.faceship.browse.FakeGameBananaRepository
import org.junit.Assert.assertEquals
import org.junit.Test

class MainFilesTest {

    private fun file(id: Long, downloads: Long, size: Long, installable: Boolean = true) = GbFile(
        id, "file$id", size, "", GbArchiveFormat.ZIP, "", downloads,
        installable = installable, blocker = if (installable) null else GbFileBlocker.ARCHIVED,
    )

    @Test
    fun `the most downloaded file comes first`() {
        val files = listOf(file(1, downloads = 687, size = 88), file(2, downloads = 2257, size = 439))

        assertEquals(listOf(2L, 1L), mainFirst(files).map { it.id })
    }

    @Test
    fun `equal downloads go by size, then by GameBanana's order`() {
        val files = listOf(file(1, 5, 10), file(2, 5, 30), file(3, 5, 10), file(4, 9, 1))

        assertEquals(listOf(4L, 2L, 1L, 3L), mainFirst(files).map { it.id })
    }

    @Test
    fun `main files are the ones that install, ranked`() {
        val details = FakeGameBananaRepository.detailsOf(1).copy(
            files = listOf(file(1, 50, 10), file(2, 900, 10, installable = false), file(3, 70, 10)),
        )

        assertEquals(listOf(3L, 1L), details.mainFiles().map { it.id })
    }

    @Test
    fun `with none that installs every file is ranked`() {
        val details = FakeGameBananaRepository.detailsOf(1).copy(
            files = listOf(file(1, 1, 10, installable = false), file(2, 2, 10, installable = false)),
        )

        assertEquals(listOf(2L, 1L), details.mainFiles().map { it.id })
    }
}
