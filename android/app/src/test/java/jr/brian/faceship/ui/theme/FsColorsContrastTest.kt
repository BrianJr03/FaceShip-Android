package jr.brian.faceship.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import jr.brian.faceship.settings.ThemeChoice
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.max
import kotlin.math.min

class FsColorsContrastTest {

    /** Every theme in both system modes; an always-dark theme gives the same palette twice. */
    private val palettes: Map<String, FsColors> = ThemeChoice.entries.flatMap { theme ->
        listOf(false, true).map { dark -> "${theme.key} ${if (dark) "dark" else "light"}" to fsColorsFor(theme, dark) }
    }.toMap()

    private fun sky(mode: String): FsSky = fsSkyFor(ThemeChoice.entries.first { mode.startsWith("${it.key} ") })

    @Test
    fun `the default theme is Observatory as before`() {
        assertEquals(DarkFsColors, fsColorsFor(ThemeChoice.Observatory, dark = true))
        assertEquals(LightFsColors, fsColorsFor(ThemeChoice.Observatory, dark = false))
        assertEquals(ThemeChoice.Observatory, ThemeChoice.fromKey(null))
        assertEquals(ThemeChoice.Observatory, ThemeChoice.fromKey("gone"))
    }

    @Test
    fun `OLED is true black, always dark, with no glow and dimmer stars`() {
        val light = fsColorsFor(ThemeChoice.Oled, dark = false)
        assertEquals(Color.Black, light.background)
        assertTrue(light.isDark)
        assertEquals(DarkFsColors.accent, light.accent)
        val oled = fsSkyFor(ThemeChoice.Oled)
        val default = FsSky()
        assertFalse(oled.nebulaGlow)
        assertTrue(oled.starCount < default.starCount && oled.starAlphaMax < default.starAlphaMax)
    }

    @Test
    fun `Galaxy is always dark, waits for the game files, and has colored sparkles`() {
        assertEquals(GalaxyFsColors, fsColorsFor(ThemeChoice.Galaxy, dark = false))
        assertTrue(ThemeChoice.Galaxy.alwaysDark && ThemeChoice.Galaxy.needsGameFiles)
        assertEquals(ThemeChoice.Galaxy, ThemeChoice.entries.last())
        assertEquals(DarkFsColors.danger, GalaxyFsColors.danger)
        assertTrue(fsSkyFor(ThemeChoice.Galaxy).sparkleColors.isNotEmpty())
        ThemeChoice.entries.filter { it != ThemeChoice.Galaxy }.forEach {
            assertFalse(it.key, it.needsGameFiles)
            assertTrue(it.key, fsSkyFor(it).sparkleColors.isEmpty())
        }
    }

    @Test
    fun `each theme follows the system's light and dark mode unless it is always dark`() =
        ThemeChoice.entries.forEach { theme ->
            assertTrue(fsColorsFor(theme, dark = true).isDark)
            assertEquals(theme.key, !theme.alwaysDark, !fsColorsFor(theme, dark = false).isDark)
        }

    @Test
    fun `theme keys are unique and read back`() {
        assertEquals(ThemeChoice.entries.size, ThemeChoice.entries.map { it.key }.toSet().size)
        ThemeChoice.entries.forEach { assertEquals(it, ThemeChoice.fromKey(it.key)) }
    }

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
        val through = sky(mode).starAlphaMax * (1f - c.glass.alpha)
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

    /** The game's skybox under its scrim, at its worst: a pure white pixel. */
    @Test
    fun textIsReadableOnTheSkyboxScrim() = palettes.forEach { (mode, c) ->
        val scrim = c.background.copy(alpha = sky(mode).backdropScrimAlpha).compositeOver(Color.White)
        assertContrast("$mode textPrimary on scrim", c.textPrimary, scrim, BODY)
        assertContrast("$mode textSecondary on scrim", c.textSecondary, scrim, BODY)
        assertContrast("$mode accent on scrim", c.accent, scrim, BODY)
        assertContrast("$mode focusRing on scrim", c.focusRing, scrim, NON_TEXT)
    }

    private companion object {
        const val BODY = 4.5
        const val NON_TEXT = 3.0
        const val STAR_THROUGH_GLASS = 0.2f
    }
}
