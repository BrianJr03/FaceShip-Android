package jr.brian.faceship.themeart

import java.io.File
import java.nio.ByteBuffer

/**
 * JNI to libfaceship_front.so (android/front `theme_art.rs`). Call off the main thread, through
 * [ThemeArtRepository].
 */
internal object ThemeArtBridge {

    init {
        System.loadLibrary("faceship_front")
    }

    /**
     * Piece [piece] of the game extracted in [extracted], no side over [maxSide]: width and height
     * as big-endian ints, then RGBA. Null when the game files don't have it.
     */
    @JvmStatic
    external fun extract(extracted: String, piece: String, maxSide: Int): ByteArray?
}

/** The extractor in libfaceship_front.so. */
internal object NativeThemeArtExtractor : ThemeArtExtractor {
    override fun extract(extracted: File, piece: ThemeArtPiece): ArtPixels? =
        ThemeArtBridge.extract(extracted.absolutePath, piece.key, piece.maxSide)?.let(::parsePixels)
}

private const val HEADER_BYTES = 8

/** The bridge's bytes as pixels; null when they don't add up. */
internal fun parsePixels(bytes: ByteArray): ArtPixels? {
    if (bytes.size < HEADER_BYTES) return null
    val header = ByteBuffer.wrap(bytes, 0, HEADER_BYTES)
    val width = header.int
    val height = header.int
    return runCatching { ArtPixels(width, height, bytes.copyOfRange(HEADER_BYTES, bytes.size)) }.getOrNull()
}
