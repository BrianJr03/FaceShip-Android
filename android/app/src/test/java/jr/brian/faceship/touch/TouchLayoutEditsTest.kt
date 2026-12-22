package jr.brian.faceship.touch

import jr.brian.faceship.ui.theme.FsTouchControls
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchLayoutEditsTest {

    private val tokens = FsTouchControls()
    private val gestures = TouchEdges(left = 24f, right = 24f, bottom = 32f)
    private val cover = TouchFrame(905f, 369f, gestures, tokens)
    private val unfolded = TouchFrame(884f, 804f, gestures, tokens)

    private fun TouchEditorState.rect(frame: TouchFrame, part: TouchPart) = frame.layout(layouts[frame.bucket]).rect(part)

    private fun assertRect(expected: TouchRect, actual: TouchRect) {
        assertEquals(expected.left, actual.left, 0.01f)
        assertEquals(expected.top, actual.top, 0.01f)
        assertEquals(expected.right, actual.right, 0.01f)
        assertEquals(expected.bottom, actual.bottom, 0.01f)
    }

    @Test
    fun `a rect becomes fractions of the safe area and back unchanged`() {
        listOf(cover, unfolded, TouchFrame(411f, 914f, gestures, tokens)).forEach { frame ->
            frame.defaults.forEach { (part, rect) ->
                val placement = frame.placementOf(rect)
                assertTrue(placement.x in 0f..1f && placement.y in 0f..1f)
                assertRect(rect, frame.rectOf(part, placement))
            }
        }
    }

    @Test
    fun `a placement keeps its spot as a share of another window of its bucket`() {
        val phone = TouchFrame(800f, 360f, gestures, tokens)
        val placement = TouchPlacement(x = 0.5f, y = 0.5f, width = 0.2f, height = 0.2f)
        val onCover = cover.rectOf(TouchPart.L3, placement)
        val onPhone = phone.rectOf(TouchPart.L3, placement)
        assertEquals(cover.safe.centerX, onCover.centerX, 0.01f)
        assertEquals(phone.safe.centerX, onPhone.centerX, 0.01f)
        assertEquals(0.2f * cover.safe.height, onCover.width, 0.01f)
    }

    @Test
    fun `no layout saved shows the defaults`() {
        assertEquals(cover.defaults, cover.layout(null).rects)
        assertEquals(cover.defaults, cover.layout(TouchLayouts()[cover.bucket]).rects)
    }

    @Test
    fun `a drag moves the part and picks it, and the first edit saves the whole layout`() {
        val before = TouchEditorState(TouchLayouts())
        val a = cover.defaults.getValue(TouchPart.A)
        val after = before.reduce(TouchEditorIntent.Move(TouchPart.A, -100f, -40f), cover)
        assertEquals(TouchPart.A, after.selected)
        assertRect(a.offset(-100f, -40f), after.rect(cover, TouchPart.A))
        assertEquals(TouchPart.entries.toSet(), after.layouts[TouchBucket.Phone]?.keys)
        TouchPart.entries.filter { it != TouchPart.A }.forEach { assertRect(cover.defaults.getValue(it), after.rect(cover, it)) }
        assertNull(after.layouts[TouchBucket.Large])
    }

    @Test
    fun `a drag past an edge stops at the safe area`() {
        val state = TouchEditorState(TouchLayouts())
            .reduce(TouchEditorIntent.Move(TouchPart.RT, 5000f, -5000f), cover)
            .reduce(TouchEditorIntent.Move(TouchPart.LeftStick, -5000f, 5000f), cover)
        val rt = state.rect(cover, TouchPart.RT)
        assertEquals(cover.safe.right, rt.right, 0.01f)
        assertEquals(cover.safe.top, rt.top, 0.01f)
        val zone = state.rect(cover, TouchPart.LeftStick)
        assertEquals(cover.safe.left, zone.left, 0.01f)
        assertEquals(cover.safe.bottom, zone.bottom, 0.01f)
    }

    @Test
    fun `resizing keeps the center and stays between 48 dp and the largest size`() {
        val y = cover.defaults.getValue(TouchPart.Y)
        val larger = TouchEditorState(TouchLayouts()).reduce(TouchEditorIntent.Resize(TouchPart.Y, tokens.resizeStep), cover)
        val big = larger.rect(cover, TouchPart.Y)
        assertEquals(y.width * tokens.resizeStep, big.width, 0.01f)
        assertEquals(y.centerX, big.centerX, 0.01f)
        assertEquals(y.centerY, big.centerY, 0.01f)

        val tiny = larger.reduce(TouchEditorIntent.Resize(TouchPart.Y, 0.01f), cover).rect(cover, TouchPart.Y)
        assertEquals(tokens.minTarget.value, tiny.width, 0.01f)
        val pill = larger.reduce(TouchEditorIntent.Resize(TouchPart.RT, 0.01f), cover).rect(cover, TouchPart.RT)
        assertEquals(tokens.minTarget.value, pill.height, 0.01f)
        assertEquals(tokens.shoulderWidth.value / tokens.shoulderHeight.value, pill.width / pill.height, 0.01f)
        val dpad = larger.reduce(TouchEditorIntent.Resize(TouchPart.DPad, 0.01f), cover).rect(cover, TouchPart.DPad)
        assertEquals(tokens.minStick.value, dpad.width, 0.01f)

        val huge = larger.reduce(TouchEditorIntent.Resize(TouchPart.Y, 100f), cover).rect(cover, TouchPart.Y)
        assertEquals(tokens.faceButton.value * tokens.maxScale, huge.width, 0.01f)
        assertTrue(cover.safe.contains(huge))
    }

    @Test
    fun `hiding takes a part out of the game's layout and its conflicts, and shows again`() {
        val hidden = TouchEditorState(TouchLayouts()).reduce(TouchEditorIntent.ToggleHidden(TouchPart.L3), cover)
        assertEquals(setOf(TouchPart.L3), cover.layout(hidden.layouts[cover.bucket]).hidden)
        assertFalse(TouchPart.L3 in cover.layout(hidden.layouts[cover.bucket]).shown)
        val moved = hidden.reduce(TouchEditorIntent.Move(TouchPart.L3, 300f, 0f), cover)
        assertEquals(setOf(TouchPart.L3), cover.layout(moved.layouts[cover.bucket]).hidden)
        val shown = moved.reduce(TouchEditorIntent.ToggleHidden(TouchPart.L3), cover)
        assertTrue(cover.layout(shown.layouts[cover.bucket]).hidden.isEmpty())
    }

    @Test
    fun `overlapping parts and the pause corner are flagged, not stopped`() {
        val a = cover.defaults.getValue(TouchPart.A)
        val b = cover.defaults.getValue(TouchPart.B)
        val state = TouchEditorState(TouchLayouts()).reduce(TouchEditorIntent.Move(TouchPart.A, b.centerX - a.centerX, b.centerY - a.centerY), cover)
        assertEquals(setOf(TouchPart.A, TouchPart.B), cover.layout(state.layouts[cover.bucket]).conflicts())
        val up = state.reduce(TouchEditorIntent.Move(TouchPart.RT, 0f, -5000f), cover)
        assertTrue(TouchPart.RT in cover.layout(up.layouts[cover.bucket]).conflicts())
    }

    @Test
    fun `reset puts only this window shape back to the defaults`() {
        val edited = TouchEditorState(TouchLayouts())
            .reduce(TouchEditorIntent.Move(TouchPart.A, -50f, 0f), cover)
            .reduce(TouchEditorIntent.Move(TouchPart.A, -50f, 0f), unfolded)
        val reset = edited.reduce(TouchEditorIntent.Reset, cover)
        assertNull(reset.layouts[TouchBucket.Phone])
        assertNull(reset.selected)
        assertEquals(cover.defaults, cover.layout(reset.layouts[cover.bucket]).rects)
        assertEquals(edited.layouts[TouchBucket.Large], reset.layouts[TouchBucket.Large])
    }

    @Test
    fun `a touch picks the part under it, the picked one first, and empty space picks none`() {
        val layout = cover.layout()
        val a = layout.rect(TouchPart.A)
        assertEquals(TouchPart.A, hitPart(layout, null, a.centerX, a.centerY))
        assertNull(hitPart(layout, null, layout.safe.centerX, layout.safe.top + 1f))
        val zone = layout.rect(TouchPart.LeftStick)
        val moved = TouchEditorState(TouchLayouts()).reduce(TouchEditorIntent.Move(TouchPart.L3, zone.centerX - layout.rect(TouchPart.L3).centerX, zone.centerY - layout.rect(TouchPart.L3).centerY), cover)
        val overlapped = cover.layout(moved.layouts[cover.bucket])
        assertEquals(TouchPart.LeftStick, hitPart(overlapped, TouchPart.LeftStick, zone.centerX, zone.centerY))
        assertEquals(TouchPart.L3, hitPart(overlapped, TouchPart.L3, zone.centerX, zone.centerY))
    }

    @Test
    fun `the panel moves to the bottom only for a picked part under its top spot`() {
        val safe = TouchRect(16f, 16f, 889f, 321f)
        val panel = TouchRect(200f, 16f, 700f, 136f)
        assertTrue(panelOverlapsAtTop(panel, TouchRect(300f, 60f, 360f, 120f), safe))
        assertFalse(panelOverlapsAtTop(panel, TouchRect(300f, 200f, 360f, 260f), safe))
        assertFalse(panelOverlapsAtTop(panel, TouchRect(20f, 60f, 80f, 120f), safe))
        val atBottom = TouchRect(200f, 201f, 700f, 321f)
        assertTrue(panelOverlapsAtTop(atBottom, TouchRect(300f, 60f, 360f, 120f), safe))
        assertFalse(panelOverlapsAtTop(panel, null, safe))
    }
}
