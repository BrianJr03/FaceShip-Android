package jr.brian.faceship.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.max
import kotlin.math.min

class FsColorsContrastTest {

    private val palettes = mapOf("light" to LightFsColors, "dark" to DarkFsColors)

    private fun contrast(a: Color, b: Color): Double {
        val la = a.luminance() + 0.05
        val lb = b.luminance() + 0.05
        return max(la, lb) / min(la, lb)
    }

    private fun assertContrast(name: String, fg: Color, bg: Color, minimum: Double) {
        val ratio = contrast(fg, bg)
        assertTrue("$name is $ratio:1, needs $minimum:1", ratio >= minimum)
    }

    /** Opaque panels, the nebula glows at full strength, and glass over each of them. */
    private fun grounds(c: FsColors): Map<String, Color> {
        val skies = mapOf("background" to c.background, "nebulaPrimary" to c.nebulaPrimary, "nebulaSecondary" to c.nebulaSecondary)
        return skies + mapOf("surface" to c.surface, "surfaceHigh" to c.surfaceHigh) +
            skies.map { (name, sky) -> "glass on $name" to c.glass.compositeOver(sky) } +
            skies.map { (name, sky) -> "glassHigh on $name" to c.glassHigh.compositeOver(sky) }
    }

    @Test
    fun textIsReadableOnEveryGround() = palettes.forEach { (mode, c) ->
        grounds(c).forEach { (ground, bg) ->
            assertContrast("$mode textPrimary on $ground", c.textPrimary, bg, BODY)
            assertContrast("$mode textSecondary on $ground", c.textSecondary, bg, BODY)
        }
    }

    @Test
    fun goldFillsKeepTheirLabelReadable() = palettes.forEach { (mode, c) ->
        assertContrast("$mode onAccent on accentFill", c.onAccent, c.accentFill, BODY)
        assertContrast("$mode onAccent on accentFillHigh", c.onAccent, c.accentFillHigh, BODY)
    }

    /** A star at full brightness behind a glass panel shows at most [STAR_THROUGH_GLASS] of it. */
    @Test
    fun glassDimsTheStarsBehindIt() = palettes.forEach { (mode, c) ->
        val through = FsSky().starAlphaMax * (1f - c.glass.alpha)
        assertTrue("$mode glass lets $through of a star through", through <= STAR_THROUGH_GLASS)
    }

    @Test
    fun focusRingStandsOutOnEveryGround() = palettes.forEach { (mode, c) ->
        grounds(c).forEach { (ground, bg) ->
            assertContrast("$mode focusRing on $ground", c.focusRing, bg, NON_TEXT)
        }
    }

    @Test
    fun goldReadsAsTextOnEveryGround() = palettes.forEach { (mode, c) ->
        grounds(c).forEach { (ground, bg) ->
            assertContrast("$mode accent on $ground", c.accent, bg, BODY)
        }
    }

    @Test
    fun statusTonesAreReadableOnTheirContainers() = palettes.forEach { (mode, c) ->
        listOf(c.info, c.warning, c.danger, c.success).forEach { tone ->
            val container = c.toneContainer(tone)
            assertContrast("$mode tone label", tone, container, BODY)
            assertContrast("$mode text on tone container", c.textSecondary, container, BODY)
        }
    }

    @Test
    fun statusTonesReadOnTheSky() = palettes.forEach { (mode, c) ->
        listOf(c.danger, c.warning, c.success, c.info).forEach { tone ->
            assertContrast("$mode tone on background", tone, c.background, BODY)
        }
    }

    private companion object {
        const val BODY = 4.5
        const val NON_TEXT = 3.0
        const val STAR_THROUGH_GLASS = 0.2f
    }
}
