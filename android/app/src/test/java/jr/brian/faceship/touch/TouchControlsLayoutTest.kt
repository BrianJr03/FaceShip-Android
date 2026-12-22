package jr.brian.faceship.touch

import jr.brian.faceship.ui.theme.FsTouchControls
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchControlsLayoutTest {

    private val tokens = FsTouchControls()
    private val gestures = TouchEdges(left = 24f, right = 24f, bottom = 32f)

    private data class Window(val name: String, val width: Float, val height: Float, val edges: TouchEdges, val bucket: TouchBucket)

    /** The game is landscape only; upright windows come from a split screen. */
    private val windows = listOf(
        Window("Fold cover", 905f, 369f, gestures, TouchBucket.Phone),
        Window("phone", 800f, 360f, TouchEdges(), TouchBucket.Phone),
        Window("phone, gestures", 800f, 360f, gestures, TouchBucket.Phone),
        Window("phone with a cutout", 780f, 360f, TouchEdges(left = 32f, top = 24f, right = 24f, bottom = 32f), TouchBucket.Phone),
        Window("small phone", 640f, 360f, gestures, TouchBucket.Phone),
        Window("short window", 800f, 320f, gestures, TouchBucket.Phone),
        Window("Thor top screen", 832f, 468f, TouchEdges(), TouchBucket.Phone),
        Window("Fold unfolded", 841f, 701f, gestures, TouchBucket.Large),
        Window("Fold 7 unfolded", 884f, 804f, gestures, TouchBucket.Large),
        Window("tablet", 1280f, 800f, gestures, TouchBucket.Large),
        Window("phone upright", 411f, 914f, gestures, TouchBucket.Portrait),
        Window("unfolded upright", 701f, 841f, gestures, TouchBucket.Portrait),
    )

    private fun frame(window: Window) = TouchFrame(window.width, window.height, window.edges, tokens)

    @Test
    fun `each window gets its bucket`() {
        windows.forEach { assertEquals(it.name, it.bucket, frame(it).bucket) }
    }

    @Test
    fun `every part is placed, inside the safe area`() {
        windows.forEach { window ->
            val layout = frame(window).layout()
            assertEquals(window.name, TouchPart.entries.toSet(), layout.rects.keys)
            assertTrue(window.name, layout.hidden.isEmpty())
            layout.rects.forEach { (part, rect) -> assertTrue("${window.name}: $part $rect", layout.safe.contains(rect)) }
            assertTrue("${window.name}: safe left", layout.safe.left >= window.edges.left)
            assertTrue("${window.name}: safe bottom", layout.safe.bottom <= window.height - window.edges.bottom)
        }
    }

    @Test
    fun `nothing overlaps and the pause corner stays clear`() {
        windows.forEach { window ->
            val layout = frame(window).layout()
            val rects = layout.rects.entries.toList()
            rects.forEachIndexed { i, (part, rect) ->
                assertFalse("${window.name}: $part and the pause corner", rect.overlaps(layout.pauseCorner))
                rects.drop(i + 1).forEach { (other, otherRect) ->
                    assertFalse("${window.name}: $part $rect and $other $otherRect", partsOverlap(rect, part.round, otherRect, other.round))
                }
            }
            assertTrue(window.name, layout.conflicts().isEmpty())
        }
    }

    @Test
    fun `every button is at least 48 dp and the sticks and D-pad leave 48 dp directions`() {
        windows.forEach { window ->
            val layout = frame(window).layout()
            layout.rects.forEach { (part, rect) ->
                val least = if (part.control != null) 48f else 96f
                assertTrue("${window.name}: $part ${rect.width}x${rect.height}", rect.width >= least - 0.01f && rect.height >= least - 0.01f)
            }
            assertTrue("${window.name}: left stick base", layout.stickBase(TouchPart.LeftStick) >= 96f - 0.01f)
            assertTrue("${window.name}: stick at rest", layout.rect(TouchPart.LeftStick).contains(layout.stickRest))
        }
    }

    @Test
    fun `a roomy phone gets full size buttons and a small one shrinks them evenly`() {
        val cover = frame(windows.first { it.name == "Fold cover" }).layout()
        assertEquals(tokens.faceButton.value, cover.rect(TouchPart.A).width, 0.01f)
        assertEquals(tokens.shoulderHeight.value, cover.rect(TouchPart.RT).height, 0.01f)
        assertEquals(tokens.dpad.value, cover.rect(TouchPart.DPad).width, 0.01f)

        val small = frame(windows.first { it.name == "short window" }).layout()
        val scale = small.rect(TouchPart.A).width / tokens.faceButton.value
        assertTrue(scale < 1f)
        assertEquals(scale, small.rect(TouchPart.RT).height / tokens.shoulderHeight.value, 0.01f)
        assertEquals(scale, small.rect(TouchPart.DPad).width / tokens.dpad.value, 0.01f)
    }

    @Test
    fun `a large screen gets the large sizes`() {
        val unfolded = frame(windows.first { it.name == "Fold 7 unfolded" }).layout()
        assertEquals(tokens.faceButton.value * tokens.largeScale, unfolded.rect(TouchPart.A).width, 0.01f)
        assertEquals(tokens.rightStickLarge.value, unfolded.rect(TouchPart.RightStick).width, 0.01f)
    }

    @Test
    fun `thumb zones in landscape`() {
        windows.filter { it.bucket != TouchBucket.Portrait }.forEach { window ->
            val layout = frame(window).layout()
            val name = window.name
            val face = listOf(TouchPart.A, TouchPart.B, TouchPart.X, TouchPart.Y).map(layout::rect)
            val a = layout.rect(TouchPart.A)
            assertEquals(name, layout.safe.bottom, a.bottom, 0.01f)
            assertTrue(name, face.all { it.centerX > layout.safe.centerX })
            listOf(TouchPart.RT, TouchPart.RB).map(layout::rect).forEach { shoulder ->
                assertTrue(name, face.all { shoulder.bottom <= it.top + 0.01f })
                assertTrue(name, shoulder.centerX > layout.safe.centerX)
            }
            val zone = layout.rect(TouchPart.LeftStick)
            assertEquals(name, layout.safe.left, zone.left, 0.01f)
            assertEquals(name, layout.safe.bottom, zone.bottom, 0.01f)
            listOf(TouchPart.LT, TouchPart.LB).map(layout::rect).forEach { shoulder ->
                assertTrue(name, shoulder.bottom <= zone.top + 0.01f)
                assertTrue(name, shoulder.centerX < layout.safe.centerX)
            }
            assertTrue(name, layout.rect(TouchPart.DPad).centerX < layout.safe.centerX)
            assertTrue(name, layout.rect(TouchPart.RightStick).centerX > layout.safe.centerX)
            val back = layout.rect(TouchPart.Back)
            val start = layout.rect(TouchPart.Start)
            assertTrue(name, back.right <= start.left)
            assertTrue(name, back.left > zone.right && start.right < face.minOf { it.left })
        }
    }

    @Test
    fun `RB and RT stay out of the pause button's corner, above the face buttons or beside it`() {
        windows.forEach { window ->
            val layout = frame(window).layout()
            listOf(TouchPart.RT, TouchPart.RB).forEach { part ->
                val rect = layout.rect(part)
                assertFalse("${window.name}: $part", rect.overlaps(layout.pauseCorner))
                assertTrue("${window.name}: $part", rect.bottom <= layout.rect(TouchPart.Y).top + 0.01f)
            }
        }
        val roomy = frame(windows.first { it.name == "Fold cover" }).layout()
        assertEquals(roomy.safe.right, roomy.rect(TouchPart.RT).right, 0.01f)
    }

    @Test
    fun `the pause corner follows the pause button to the left in a right-to-left language`() {
        val frame = TouchFrame(800f, 360f, gestures, tokens, pauseAtLeft = true)
        assertEquals(0f, frame.pauseCorner.left, 0.01f)
        assertTrue(frame.layout().conflicts().isEmpty())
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
    fun `the D-pad presses the arm nearest by angle and nothing in its middle`() {
        val size = 132f
        val dead = tokens.dpadDeadShare
        assertNull(dpadDirection(66f, 66f, size, dead))
        assertEquals(TouchControl.DpadUp, dpadDirection(66f, 5f, size, dead))
        assertEquals(TouchControl.DpadDown, dpadDirection(70f, 130f, size, dead))
        assertEquals(TouchControl.DpadLeft, dpadDirection(2f, 60f, size, dead))
        assertEquals(TouchControl.DpadRight, dpadDirection(128f, 80f, size, dead))
        assertEquals(TouchControl.DpadRight, dpadDirection(200f, 66f, size, dead))
    }
}
