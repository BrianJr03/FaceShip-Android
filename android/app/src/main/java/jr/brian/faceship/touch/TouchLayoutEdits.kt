package jr.brian.faceship.touch

import androidx.compose.runtime.Immutable

/** The layout editor: the player's [layouts] as edited so far, and the part picked to resize or hide. */
@Immutable
data class TouchEditorState(val layouts: TouchLayouts, val selected: TouchPart? = null)

sealed interface TouchEditorIntent {
    /** A part touched, or the empty space (null). */
    data class Select(val part: TouchPart?) : TouchEditorIntent

    /** [part] dragged by [dx], [dy] dp. */
    data class Move(val part: TouchPart, val dx: Float, val dy: Float) : TouchEditorIntent

    /** [part] scaled by [factor] about its center (a pinch, or a Smaller or Larger step). */
    data class Resize(val part: TouchPart, val factor: Float) : TouchEditorIntent

    data class ToggleHidden(val part: TouchPart) : TouchEditorIntent

    /** This window shape's layout back to the defaults. */
    data object Reset : TouchEditorIntent
}

/**
 * The next state for [intent] in [frame]'s window. The first change to a window shape saves
 * every part of it, so the layout stays whole; every change keeps the part inside the safe area
 * and at least its smallest size. Other window shapes' layouts are untouched.
 */
fun TouchEditorState.reduce(intent: TouchEditorIntent, frame: TouchFrame): TouchEditorState = when (intent) {
    is TouchEditorIntent.Select -> copy(selected = intent.part)
    TouchEditorIntent.Reset -> copy(layouts = TouchLayouts(layouts.buckets - frame.bucket), selected = null)
    is TouchEditorIntent.Move -> edit(frame, intent.part) { rect, _ -> rect.offset(intent.dx, intent.dy) }
    is TouchEditorIntent.Resize -> edit(frame, intent.part) { rect, _ ->
        TouchRect.centered(rect.centerX, rect.centerY, rect.width * intent.factor, rect.height * intent.factor)
    }
    is TouchEditorIntent.ToggleHidden -> {
        val placements = placements(frame)
        val placement = placements.getValue(intent.part)
        withPlacements(frame, placements + (intent.part to placement.copy(hidden = !placement.hidden)))
    }
}

/** This window shape's placements: as saved, else the defaults. */
fun TouchEditorState.placements(frame: TouchFrame): Map<TouchPart, TouchPlacement> {
    val saved = layouts[frame.bucket].orEmpty()
    return frame.defaults.mapValues { (part, rect) -> saved[part] ?: frame.placementOf(rect) }
}

private fun TouchEditorState.edit(frame: TouchFrame, part: TouchPart, change: (TouchRect, TouchPlacement) -> TouchRect): TouchEditorState {
    val placements = placements(frame)
    val placement = placements.getValue(part)
    val rect = frame.fit(part, change(frame.rectOf(part, placement), placement))
    return withPlacements(frame, placements + (part to frame.placementOf(rect, placement.hidden))).copy(selected = part)
}

private fun TouchEditorState.withPlacements(frame: TouchFrame, placements: Map<TouchPart, TouchPlacement>) =
    copy(layouts = TouchLayouts(layouts.buckets + (frame.bucket to placements)))
