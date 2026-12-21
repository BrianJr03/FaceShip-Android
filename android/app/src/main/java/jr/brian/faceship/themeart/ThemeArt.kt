package jr.brian.faceship.themeart

import androidx.compose.runtime.Immutable
import java.io.File

/**
 * A picture the Galaxy theme takes from the player's game files. [key] is the extractor's name
 * for it (android/front `theme_art.rs`); [maxSide] the largest side it is saved at.
 */
enum class ThemeArtPiece(val key: String, val maxSide: Int) {
    LOGO("logo", 512),
    BACKDROP("backdrop", 1024),
    STAR_POINTER("star_pointer", 256),
    STAR_ICON("star_icon", 256),
    SHIP("ship", 512),
}

/**
 * The Galaxy theme's pictures as PNG file paths in the app's no-backup folder, readable from the
 * game's process too. A piece is null when the player's game files don't have it. A path changes
 * whenever the art is rebuilt, so it can be an image cache key as is.
 */
@Immutable
data class ThemeArt(
    val logo: String? = null,
    val backdrop: String? = null,
    val starPointer: String? = null,
    val starIcon: String? = null,
    val ship: String? = null,
    /** Star Bits: no certain place in the game files yet, so always null for now. */
    val starBit: String? = null,
) {
    fun path(piece: ThemeArtPiece): String? = when (piece) {
        ThemeArtPiece.LOGO -> logo
        ThemeArtPiece.BACKDROP -> backdrop
        ThemeArtPiece.STAR_POINTER -> starPointer
        ThemeArtPiece.STAR_ICON -> starIcon
        ThemeArtPiece.SHIP -> ship
    }

    /** The pieces the game files didn't have. */
    val missing: List<ThemeArtPiece>
        get() = ThemeArtPiece.entries.filter { path(it) == null }

    internal companion object {
        fun of(paths: Map<ThemeArtPiece, String>) = ThemeArt(
            logo = paths[ThemeArtPiece.LOGO],
            backdrop = paths[ThemeArtPiece.BACKDROP],
            starPointer = paths[ThemeArtPiece.STAR_POINTER],
            starIcon = paths[ThemeArtPiece.STAR_ICON],
            ship = paths[ThemeArtPiece.SHIP],
        )
    }
}

/** Why building the art stopped; the UI picks the words. */
enum class ThemeArtFailure {
    /** `extracted/` has no game in it. */
    NO_GAME_FILES,

    /** The game files have none of the pictures. */
    NOTHING_FOUND,

    /** The pictures couldn't be saved (storage full, for one). */
    NOT_SAVED,
}

@Immutable
sealed interface ThemeArtState {
    /** No art built (or it was cleared). */
    data object None : ThemeArtState

    /** Building, [progress] from 0 to 1. */
    data class Building(val progress: Float) : ThemeArtState

    /** Art to draw; [partial] when some pieces are missing ([ThemeArt.missing]). */
    data class Ready(val art: ThemeArt, val partial: Boolean) : ThemeArtState

    data class Failed(val reason: ThemeArtFailure) : ThemeArtState
}

/** A decoded picture: 8-bit RGBA, not premultiplied, rows top to bottom. */
class ArtPixels(val width: Int, val height: Int, val rgba: ByteArray) {
    init {
        require(width > 0 && height > 0 && rgba.size.toLong() == width.toLong() * height * BYTES_PER_PIXEL) {
            "$width x $height doesn't match ${rgba.size} bytes"
        }
    }

    private companion object {
        const val BYTES_PER_PIXEL = 4
    }
}

/** Reads one piece out of the game extracted in a folder; null when it isn't there. Blocking. */
fun interface ThemeArtExtractor {
    fun extract(extracted: File, piece: ThemeArtPiece): ArtPixels?
}
