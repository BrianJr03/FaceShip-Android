package jr.brian.faceship.touch

import android.content.Context
import android.util.Log
import androidx.compose.runtime.Immutable
import java.io.File
import java.io.IOException
import org.json.JSONException
import org.json.JSONObject

/**
 * Where the player put one part: its center ([x], [y]) as fractions of the safe area's width and
 * height, and its [width] and [height] as fractions of the safe area's shorter side, so a layout
 * keeps its shape on any window of its [TouchBucket].
 */
@Immutable
data class TouchPlacement(val x: Float, val y: Float, val width: Float, val height: Float, val hidden: Boolean = false)

/** The player's layouts, one per window bucket; a bucket without one uses the defaults. */
@Immutable
data class TouchLayouts(val buckets: Map<TouchBucket, Map<TouchPart, TouchPlacement>> = emptyMap()) {
    operator fun get(bucket: TouchBucket): Map<TouchPart, TouchPlacement>? = buckets[bucket]

    fun with(bucket: TouchBucket, placements: Map<TouchPart, TouchPlacement>) = TouchLayouts(buckets + (bucket to placements))

    fun without(bucket: TouchBucket) = TouchLayouts(buckets - bucket)
}

/**
 * The saved layouts as JSON, versioned: another [VERSION]'s file, unknown buckets and parts, and
 * values that aren't numbers are left out, so an older or newer app never misplaces a control.
 */
object TouchLayoutCodec {
    const val VERSION = 1
    private const val KEY_VERSION = "version"
    private const val KEY_BUCKETS = "buckets"
    private const val KEY_X = "x"
    private const val KEY_Y = "y"
    private const val KEY_WIDTH = "width"
    private const val KEY_HEIGHT = "height"
    private const val KEY_HIDDEN = "hidden"

    fun encode(layouts: TouchLayouts): String {
        val buckets = JSONObject()
        layouts.buckets.forEach { (bucket, placements) ->
            val parts = JSONObject()
            placements.forEach { (part, placement) ->
                parts.put(
                    part.key,
                    JSONObject()
                        .put(KEY_X, placement.x.toDouble())
                        .put(KEY_Y, placement.y.toDouble())
                        .put(KEY_WIDTH, placement.width.toDouble())
                        .put(KEY_HEIGHT, placement.height.toDouble())
                        .put(KEY_HIDDEN, placement.hidden),
                )
            }
            buckets.put(bucket.key, parts)
        }
        return JSONObject().put(KEY_VERSION, VERSION).put(KEY_BUCKETS, buckets).toString()
    }

    /** The layouts in [text]; none when it isn't this version's JSON. */
    fun decode(text: String): TouchLayouts {
        val root = try {
            JSONObject(text)
        } catch (_: JSONException) {
            return TouchLayouts()
        }
        if (root.optInt(KEY_VERSION, -1) != VERSION) return TouchLayouts()
        val buckets = root.optJSONObject(KEY_BUCKETS) ?: return TouchLayouts()
        val decoded = buckets.keys().asSequence().mapNotNull { bucketKey ->
            val bucket = TouchBucket.fromKey(bucketKey) ?: return@mapNotNull null
            val parts = buckets.optJSONObject(bucketKey) ?: return@mapNotNull null
            val placements = parts.keys().asSequence().mapNotNull { partKey ->
                val part = TouchPart.fromKey(partKey) ?: return@mapNotNull null
                parts.optJSONObject(partKey)?.toPlacement()?.let { part to it }
            }.toMap()
            if (placements.isEmpty()) null else bucket to placements
        }.toMap()
        return TouchLayouts(decoded)
    }

    private fun JSONObject.toPlacement(): TouchPlacement? {
        val values = listOf(KEY_X, KEY_Y, KEY_WIDTH, KEY_HEIGHT).map { optDouble(it, Double.NaN).toFloat() }
        if (values.any { !it.isFinite() } || values[2] <= 0f || values[3] <= 0f) return null
        return TouchPlacement(values[0], values[1], values[2], values[3], optBoolean(KEY_HIDDEN, false))
    }
}

/**
 * The saved layouts in one small file, [FILE_NAME] in the app's files (backed up with the
 * settings). Both processes use it: Settings' editor and the game's own, and the game reads it as
 * it starts. A plain file read fresh each time rather than preferences, which each process would
 * cache and write back over the other's changes.
 */
class TouchLayoutStore(private val file: File) {

    fun load(): TouchLayouts = try {
        if (file.exists()) TouchLayoutCodec.decode(file.readText()) else TouchLayouts()
    } catch (e: IOException) {
        Log.w(TAG, "touch layout not read", e)
        TouchLayouts()
    }

    /** Written whole to a temporary file first, so a crash mid-write never leaves half a layout. */
    fun save(layouts: TouchLayouts): Boolean = try {
        val temporary = File(file.parentFile, "${file.name}.new")
        temporary.writeText(TouchLayoutCodec.encode(layouts))
        if (!temporary.renameTo(file)) throw IOException("rename to ${file.name} failed")
        true
    } catch (e: IOException) {
        Log.w(TAG, "touch layout not saved", e)
        false
    }

    companion object {
        const val FILE_NAME = "touch_layout.json"
        private const val TAG = "FaceShipTouch"

        fun of(context: Context) = TouchLayoutStore(File(context.filesDir, FILE_NAME))
    }
}
