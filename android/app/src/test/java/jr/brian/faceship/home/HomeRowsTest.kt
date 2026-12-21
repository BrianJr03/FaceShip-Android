package jr.brian.faceship.home

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeRowsTest {

    private fun keys(mods: List<ModItem>) = homeRows(mods).map { it.key }

    @Test
    fun `a mod keeps its key when it moves from Off to On`() {
        val before = keys(listOf(ModItem("a", enabled = true, position = 1), ModItem("b", enabled = false)))
        val after = keys(
            listOf(ModItem("a", enabled = true, position = 1), ModItem("b", enabled = true, position = 2)),
        )

        val bBefore = before.single { it.endsWith("b") }
        assertTrue(bBefore in after)
        assertTrue(before.indexOf(bBefore) != after.indexOf(bBefore))
    }

    @Test
    fun `sections in order, empty ones dropped`() {
        val rows = homeRows(listOf(ModItem("a", enabled = false)))

        assertEquals(listOf(HomeRow.Header(on = false), HomeRow.Mod(ModItem("a", enabled = false))), rows)
        assertEquals(rows.size, rows.map { it.key }.toSet().size)
    }
}
