package jr.brian.faceship.ui.theme

import androidx.compose.ui.graphics.Color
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

    @Test
    fun textIsReadableOnEverySurface() = palettes.forEach { (mode, c) ->
        listOf(c.background, c.surface, c.surfaceHigh).forEach { bg ->
            assertContrast("$mode textPrimary", c.textPrimary, bg, BODY)
            assertContrast("$mode textSecondary", c.textSecondary, bg, BODY)
        }
    }

    @Test
    fun accentFillsKeepTheirLabelReadable() = palettes.forEach { (mode, c) ->
        assertContrast("$mode onAccent on accent", c.onAccent, c.accent, BODY)
        assertContrast("$mode onAccent on accentFocused", c.onAccent, c.accentFocused, BODY)
    }

    @Test
    fun focusRingStandsOutFromTheBackground() = palettes.forEach { (mode, c) ->
        assertContrast("$mode accent ring", c.accent, c.background, NON_TEXT)
        assertContrast("$mode accent ring on surface", c.accent, c.surface, NON_TEXT)
    }

    @Test
    fun statusTonesAreReadableOnTheirContainers() = palettes.forEach { (mode, c) ->
        listOf(c.accent, c.warning, c.danger, c.success).forEach { tone ->
            val container = c.toneContainer(tone)
            assertContrast("$mode tone label", tone, container, BODY)
            assertContrast("$mode text on tone container", c.textSecondary, container, BODY)
        }
    }

    private companion object {
        const val BODY = 4.5
        const val NON_TEXT = 3.0
    }
}
