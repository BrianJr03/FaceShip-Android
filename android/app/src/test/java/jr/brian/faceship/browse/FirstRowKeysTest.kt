package jr.brian.faceship.browse

import org.junit.Assert.assertEquals
import org.junit.Test

class FirstRowKeysTest {

    @Test
    fun `the first card's row is every card beside it, not the header above`() {
        val rows = listOf<Pair<Any, Int>>("header" to 0, 1L to 1, 2L to 1, 3L to 1, 4L to 2)
        assertEquals(setOf<Any>(1L, 2L, 3L), firstRowKeys(rows, firstKey = 1L))
    }

    @Test
    fun `no first row while the first card is scrolled out`() {
        val rows = listOf<Pair<Any, Int>>(4L to 2, 5L to 2)
        assertEquals(emptySet<Any>(), firstRowKeys(rows, firstKey = 1L))
    }

    @Test
    fun `no first row without cards`() {
        assertEquals(emptySet<Any>(), firstRowKeys(listOf("header" to 0), firstKey = null))
    }
}
