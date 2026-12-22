package jr.brian.faceship.touch

import jr.brian.faceship.ui.theme.FsTouchControls
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchControlsLayoutTest {

    private val tokens = FsTouchControls()
    private val gestures = TouchEdges(left = 24f, right = 24f, bottom = 32f)

    private data class Window(val name: String, val width: Float, val height: Float, val edges: TouchEdges)

    /** The game is landscape only; upright is a 411 dp phone at its narrowest, as in the previews. */
    private val windows = listOf(
        Window("phone", 800f, 360f, TouchEdges()),
        Window("phone, gestures", 800f, 360f, gestures),
        Window("small phone", 640f, 360f, gestures),
        Window("phone with a cutout", 780f, 360f, TouchEdges(left = 32f, top = 24f, right = 24f, bottom = 32f)),
        Window("phone upright", 411f, 914f, gestures),
        Window("unfolded", 841f, 701f, gestures),
        Window("unfolded upright", 701f, 841f, gestures),
        Window("Thor top screen", 832f, 468f, TouchEdges()),
        Window("short window", 800f, 320f, gestures),
    )

    private fun layout(window: Window) = touchControlsLayout(window.width, window.height, window.edges, tokens)

    @Test
    fun `every control sits inside the safe area`() {
        windows.forEach { window ->
            val layout = layout(window)
            val safe = layout.safe
            assertTrue("${window.name}: stick zone", safe.contains(layout.stickZone))
            layout.buttons.forEach { (control, rect) -> assertTrue("${window.name}: $control", safe.contains(rect)) }
            assertTrue("${window.name}: safe left", safe.left >= window.edges.left)
            assertTrue("${window.name}: safe bottom", safe.bottom <= window.height - window.edges.bottom)
        }
    }

    @Test
    fun `nothing overlaps`() {
        windows.forEach { window ->
            val layout = layout(window)
            val rects = layout.buttons.entries.toList()
            rects.forEachIndexed { i, (control, rect) ->
                assertFalse("${window.name}: $control and the stick", rect.overlaps(layout.stickZone))
                rects.drop(i + 1).forEach { (other, otherRect) ->
                    assertFalse("${window.name}: $control and $other", rect.overlaps(otherRect))
                }
            }
            assertTrue(
                "${window.name}: a group's gap between the stick and the buttons",
                layout.buttonsBounds.left - layout.stickZone.right >= tokens.groupGap.value - 0.01f,
            )
        }
    }

    @Test
    fun `every target is at least 48 dp and the stick's base fits its zone`() {
        windows.forEach { window ->
            val layout = layout(window)
            layout.buttons.forEach { (control, rect) ->
                assertTrue("${window.name}: $control ${rect.width}x${rect.height}", rect.width >= 48f && rect.height >= 48f)
            }
            assertTrue("${window.name}: zone width", layout.stickZone.width >= layout.stickBase)
            assertTrue("${window.name}: zone height", layout.stickZone.height >= layout.stickBase)
            assertTrue("${window.name}: stick at rest", layout.stickZone.contains(layout.stickRest))
        }
    }

    @Test
    fun `the buttons stay below the pause button`() {
        windows.filter { it.name != "short window" }.forEach { window ->
            val layout = layout(window)
            assertTrue("${window.name}", layout.buttonsBounds.top >= window.edges.top + tokens.pauseReserve.value - 0.01f)
        }
    }

    @Test
    fun `a phone gets full size buttons and a short window shrinks them evenly`() {
        val phone = layout(windows.first { it.name == "phone, gestures" })
        assertEquals(tokens.primaryButton.value, phone.buttons.getValue(TouchControl.A).width, 0.01f)
        assertEquals(tokens.button.value, phone.buttons.getValue(TouchControl.B).width, 0.01f)
        assertEquals(tokens.pillHeight.value, phone.buttons.getValue(TouchControl.Z).height, 0.01f)

        val short = layout(windows.first { it.name == "short window" })
        val a = short.buttons.getValue(TouchControl.A).width
        assertTrue(a < tokens.primaryButton.value)
        assertEquals(
            a / tokens.primaryButton.value,
            short.buttons.getValue(TouchControl.Z).height / tokens.pillHeight.value,
            0.01f,
        )
    }

    @Test
    fun `A is the biggest button and sits in the bottom right corner`() {
        windows.forEach { window ->
            val layout = layout(window)
            val a = layout.buttons.getValue(TouchControl.A)
            assertEquals(window.name, layout.safe.right, a.right, 0.01f)
            assertEquals(window.name, layout.safe.bottom, a.bottom, 0.01f)
            layout.buttons.filterKeys { it != TouchControl.A }.values.forEach { assertTrue(window.name, it.width * it.height < a.width * a.height) }
        }
    }

    @Test
    fun `an unfolded screen gets the larger stick`() {
        val unfolded = layout(windows.first { it.name == "unfolded" })
        assertEquals(tokens.stickBaseLarge.value, unfolded.stickBase, 0.01f)
        assertEquals(tokens.stickKnobLarge.value, unfolded.stickKnob, 0.01f)
        val phone = layout(windows.first { it.name == "phone" })
        assertEquals(tokens.stickBase.value, phone.stickBase, 0.01f)
        assertEquals(tokens.stickKnob.value, phone.stickKnob, 0.01f)
    }

    @Test
    fun `the stick's base comes under the thumb but stays whole in its zone`() {
        val zone = TouchRect(0f, 0f, 300f, 200f)
        assertEquals(150f to 100f, stickCenter(150f, 100f, zone, 128f))
        assertEquals(64f to 136f, stickCenter(5f, 199f, zone, 128f))
        assertEquals(236f to 64f, stickCenter(299f, 0f, zone, 128f))
    }

    @Test
    fun `the stick's push is up positive and never longer than one`() {
        assertEquals(0f to 0f, stickPush(50f, 50f, 50f, 50f, 64f))
        assertEquals(0.5f to 0f, stickPush(82f, 50f, 50f, 50f, 64f))
        val up = stickPush(50f, 50f - 128f, 50f, 50f, 64f)
        assertEquals(0f, up.first, 0.001f)
        assertEquals(1f, up.second, 0.001f)
        val corner = stickPush(50f + 200f, 50f + 200f, 50f, 50f, 64f)
        assertEquals(1f, corner.first * corner.first + corner.second * corner.second, 0.001f)
        assertTrue(corner.second < 0f)
        assertEquals(0f to 0f, stickPush(10f, 10f, 0f, 0f, 0f))
    }

    @Test
    fun `each button gives the game's default binding for its letter`() {
        assertEquals(TouchPadControl.Press(TouchPadButton.SOUTH), TouchControl.A.pad)
        assertEquals(TouchPadControl.Push(TouchPadAxis.RIGHT_TRIGGER, 1f), TouchControl.B.pad)
        assertEquals(TouchPadControl.Push(TouchPadAxis.LEFT_TRIGGER, 1f), TouchControl.Z.pad)
        assertEquals(TouchPadControl.Press(TouchPadButton.LEFT_SHOULDER), TouchControl.C.pad)
        assertEquals(TouchPadControl.Press(TouchPadButton.START), TouchControl.Plus.pad)
        assertEquals(TouchPadControl.Press(TouchPadButton.WEST), TouchControl.Spin.pad)
    }
}
