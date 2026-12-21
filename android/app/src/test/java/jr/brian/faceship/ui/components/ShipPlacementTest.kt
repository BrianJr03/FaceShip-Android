package jr.brian.faceship.ui.components

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import jr.brian.faceship.settings.ShipSize
import jr.brian.faceship.ui.theme.FsSky
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ShipPlacementTest {

    private val sky = FsSky()
    private val screen = Size(SCREEN_WIDTH, SCREEN_HEIGHT)

    private fun mark(size: ShipSize) = sky.shipScale(size).let { Size(MARK * it, MARK * it) }

    /** The game card across the top of the screen. */
    private val card = Rect(0f, 0f, SCREEN_WIDTH, CARD_BOTTOM)

    @Test
    fun `a ship resting on the game card moves just below it, at every size`() = ShipSize.entries.forEach { size ->
        val mark = mark(size)
        val room = shipRoom(screen, mark)
        val topEnd = Offset(room.width, 0f)
        assertEquals(size.name, Offset(room.width, CARD_BOTTOM + GAP), clearOf(topEnd, mark, card, room, GAP))
    }

    @Test
    fun `a ship clear of the card, or with no card, stays put`() {
        val mark = mark(ShipSize.Large)
        val room = shipRoom(screen, mark)
        val bottomEnd = Offset(room.width, room.height)
        assertEquals(bottomEnd, clearOf(bottomEnd, mark, card, room, GAP))
        assertEquals(Offset.Zero, clearOf(Offset.Zero, mark, null, room, GAP))
        assertEquals(Offset.Zero, clearOf(Offset.Zero, mark, Rect.Zero, room, GAP))
    }

    @Test
    fun `with no room below the card the ship goes above it, else stays`() {
        val mark = mark(ShipSize.Large)
        val room = shipRoom(screen, mark)
        val low = Rect(0f, SCREEN_HEIGHT - CARD_BOTTOM, SCREEN_WIDTH, SCREEN_HEIGHT)
        val spot = Offset(0f, room.height)
        assertEquals(Offset(0f, low.top - GAP - mark.height), clearOf(spot, mark, low, room, GAP))
        val whole = Rect(0f, 0f, SCREEN_WIDTH, SCREEN_HEIGHT)
        assertEquals(spot, clearOf(spot, mark, whole, room, GAP))
    }

    @Test
    fun `Large is the full mark and the smaller sizes read clearly smaller`() {
        val small = sky.shipScale(ShipSize.Small)
        val medium = sky.shipScale(ShipSize.Medium)
        assertEquals(1f, sky.shipScale(ShipSize.Large))
        assertTrue(small < medium && medium < 1f)
        assertTrue(medium - small >= MIN_STEP && 1f - medium >= MIN_STEP)
    }

    @Test
    fun `every saved spot keeps every size fully on screen`() {
        val shares = listOf(Offset(0f, 0f), Offset(1f, 1f), Offset(0.5f, 0.5f), Offset(1f, 0f), Offset(0f, 1f))
        for (size in ShipSize.entries) {
            val mark = mark(size)
            val room = shipRoom(screen, mark)
            for (share in shares) {
                assertOnScreen("$size at $share", shareToTopLeft(share, room), mark)
            }
        }
    }

    @Test
    fun `a spot saved for a small ship stays on screen after growing`() {
        val smallRoom = shipRoom(screen, mark(ShipSize.Small))
        val bottomRight = Offset(smallRoom.width, smallRoom.height)
        val share = Offset(bottomRight.x / smallRoom.width, bottomRight.y / smallRoom.height)

        val large = mark(ShipSize.Large)
        val topLeft = shareToTopLeft(share, shipRoom(screen, large))
        assertOnScreen("grown", topLeft, large)
        assertEquals(SCREEN_WIDTH, topLeft.x + large.width)
        assertEquals(SCREEN_HEIGHT, topLeft.y + large.height)
    }

    @Test
    fun `a spot saved for a large ship stays in the same corner after shrinking`() {
        val small = mark(ShipSize.Small)
        val topLeft = shareToTopLeft(Offset(1f, 1f), shipRoom(screen, small))
        assertOnScreen("shrunk", topLeft, small)
        assertEquals(SCREEN_WIDTH, topLeft.x + small.width)
    }

    @Test
    fun `an out of range share or drag is clamped`() {
        val room = shipRoom(screen, mark(ShipSize.Medium))
        assertEquals(Offset(room.width, 0f), shareToTopLeft(Offset(2f, -1f), room))
        assertEquals(Offset(0f, room.height), clampToRoom(Offset(-50f, 9_999f), room))
    }

    @Test
    fun `a mark bigger than the screen has no room and sits at the top start`() {
        val room = shipRoom(Size(MARK / 2, MARK / 2), Size(MARK, MARK))
        assertEquals(Size.Zero, room)
        assertEquals(Offset.Zero, shareToTopLeft(Offset(1f, 1f), room))
    }

    private fun assertOnScreen(label: String, topLeft: Offset, mark: Size) {
        assertTrue(label, topLeft.x >= 0f && topLeft.y >= 0f)
        assertTrue(label, topLeft.x + mark.width <= SCREEN_WIDTH && topLeft.y + mark.height <= SCREEN_HEIGHT)
    }

    private companion object {
        const val SCREEN_WIDTH = 1920f
        const val SCREEN_HEIGHT = 1080f
        const val MARK = 360f
        const val MIN_STEP = 0.2f
        const val CARD_BOTTOM = 500f
        const val GAP = 16f
    }
}
