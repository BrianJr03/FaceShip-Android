package jr.brian.faceship.drivers

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SystemGpuTest {

    @Test
    fun `Qualcomm's driver on the Thor's Adreno 740 is the known case`() {
        val thor = SystemGpu(vendor = "Qualcomm", renderer = "Adreno (TM) 740")

        assertEquals(740, thor.adrenoModel)
        assertTrue(thor.qualcommDriver)
        assertTrue(thor.losesGpuInGame)
    }

    @Test
    fun `every Adreno 7xx with Qualcomm's driver is warned about`() {
        listOf("Adreno (TM) 730", "Adreno (TM) 750", "Adreno (TM) 725", "ADRENO 710").forEach { renderer ->
            assertTrue(renderer, SystemGpu("Qualcomm", renderer).losesGpuInGame)
        }
    }

    @Test
    fun `other Adreno generations are not`() {
        listOf("Adreno (TM) 660", "Adreno (TM) 830", "Adreno (TM) 619").forEach { renderer ->
            assertFalse(renderer, SystemGpu("Qualcomm", renderer).losesGpuInGame)
        }
    }

    @Test
    fun `Mesa's driver on an Adreno 740 is not Qualcomm's`() {
        val mesa = SystemGpu(vendor = "freedreno", renderer = "FD740")
        val turnipSystem = SystemGpu(vendor = "Mesa", renderer = "Turnip Adreno (TM) 740")

        assertFalse(mesa.losesGpuInGame)
        assertEquals(740, turnipSystem.adrenoModel)
        assertFalse(turnipSystem.losesGpuInGame)
    }

    @Test
    fun `other GPUs have no Adreno model`() {
        val mali = SystemGpu(vendor = "ARM", renderer = "Mali-G715")
        val powerVr = SystemGpu(vendor = "Imagination Technologies", renderer = "PowerVR Rogue GE8320")

        assertNull(mali.adrenoModel)
        assertFalse(mali.losesGpuInGame)
        assertFalse(powerVr.losesGpuInGame)
    }
}
