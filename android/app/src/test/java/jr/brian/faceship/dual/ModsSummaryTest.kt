package jr.brian.faceship.dual

import org.junit.Assert.assertEquals
import org.junit.Test

class ModsSummaryTest {

    @Test
    fun `no mods installed`() = assertEquals(ModsSummary.NoneInstalled, modsSummary(on = 0, total = 0))

    @Test
    fun `the only mod on reads as all on, not 1 of 1`() = assertEquals(ModsSummary.AllOn(1), modsSummary(on = 1, total = 1))

    @Test
    fun `every mod on`() = assertEquals(ModsSummary.AllOn(3), modsSummary(on = 3, total = 3))

    @Test
    fun `every mod off`() = assertEquals(ModsSummary.AllOff(2), modsSummary(on = 0, total = 2))

    @Test
    fun `some on`() = assertEquals(ModsSummary.SomeOn(1, 3), modsSummary(on = 1, total = 3))
}
