package jr.brian.faceship.appicon

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import androidx.core.content.ContextCompat
import androidx.core.graphics.createBitmap
import jr.brian.faceship.R
import kotlin.math.max

/**
 * The Starship icon: the planet icon's sky (in the APK, original art) with the player's ship from
 * the theme art cache on top. Drawn in memory on the device each time; never saved by the app.
 */
internal object StarshipIcon {
    /** An adaptive icon's canvas, the part every mask shows, and the ship inside it (dp). */
    const val CANVAS_DP = 108f
    const val VISIBLE_DP = 72f
    const val SHIP_DP = 58f

    /** The shortcut's adaptive bitmap: the 108 dp canvas at 4x. */
    const val ADAPTIVE_SIDE = 432

    /** "Save icon picture": the visible part, flattened. */
    const val SAVED_SIDE = 512

    fun ship(path: String): Bitmap = checkNotNull(BitmapFactory.decodeFile(path)) { "no ship picture" }

    /**
     * [ship] over the sky on a [side] px square, then recycles [ship]. [visibleOnly] crops to the
     * part a launcher's mask shows, for a picture used as is.
     */
    fun draw(context: Context, ship: Bitmap, side: Int, visibleOnly: Boolean): Bitmap {
        val out = createBitmap(side, side)
        val canvas = Canvas(out)
        val center = side / 2f
        if (visibleOnly) canvas.scale(CANVAS_DP / VISIBLE_DP, CANVAS_DP / VISIBLE_DP, center, center)
        checkNotNull(ContextCompat.getDrawable(context, R.drawable.ic_launcher_planet_background)).apply {
            setBounds(0, 0, side, side)
            draw(canvas)
        }
        val room = side * SHIP_DP / CANVAS_DP
        val scale = room / max(ship.width, ship.height)
        val width = ship.width * scale
        val height = ship.height * scale
        val target = RectF(center - width / 2f, center - height / 2f, center + width / 2f, center + height / 2f)
        canvas.drawBitmap(ship, null, target, Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
        ship.recycle()
        return out
    }
}
