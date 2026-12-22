package jr.brian.faceship.touch

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemGestures
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import jr.brian.faceship.R
import jr.brian.faceship.ui.system.fsSafeDrawing
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The touch layout editor over the whole window: every part where the game would put it in this
 * window's shape, each with a handle (the picked one in the accent, ones that overlap another or
 * the pause button's corner in the warning color, hidden ones faint). Drag a part to move it,
 * pinch to resize, or pick it and use the panel. Nothing reaches the game while it shows. Edits
 * go to [onIntent] with the window's [TouchFrame].
 */
@Composable
fun TouchLayoutEditor(
    state: TouchEditorState,
    onIntent: (TouchEditorIntent, TouchFrame) -> Unit,
    onDone: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = FsTheme.touchControls
    val edges = editorEdges()
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    BoxWithConstraints(modifier.fillMaxSize().background(FsTheme.colors.background.copy(alpha = tokens.editorScrimAlpha))) {
        val width = maxWidth.value
        val height = maxHeight.value
        val frame = remember(width, height, edges, tokens, rtl) { TouchFrame(width, height, edges, tokens, pauseAtLeft = rtl) }
        val layout = frame.layout(state.layouts[frame.bucket])
        val conflicts = layout.conflicts()
        var panel by remember { mutableStateOf<TouchRect?>(null) }
        val send = { intent: TouchEditorIntent -> onIntent(intent, frame) }
        Box(
            Modifier
                .fillMaxSize()
                .editorGestures(layout, state.selected, panel, send),
        ) {
            PauseCornerMark(layout.pauseCorner)
            layout.rects.forEach { (part, rect) ->
                EditorPart(
                    part = part,
                    layout = layout,
                    selected = part == state.selected,
                    conflict = part in conflicts,
                    hidden = part in layout.hidden,
                    modifier = Modifier
                        .absoluteOffset(x = rect.left.dp, y = rect.top.dp)
                        .size(rect.width.dp, rect.height.dp),
                )
            }
        }
        val selectedRect = state.selected?.let(layout::rect)
        TouchEditorPanel(
            title = state.selected?.let { stringResource(it.labelRes) } ?: stringResource(frame.bucket.labelRes),
            selectedHidden = state.selected?.let { it in layout.hidden },
            overlapping = conflicts.isNotEmpty(),
            onSmaller = { state.selected?.let { send(TouchEditorIntent.Resize(it, 1f / tokens.resizeStep)) } },
            onLarger = { state.selected?.let { send(TouchEditorIntent.Resize(it, tokens.resizeStep)) } },
            onToggleHidden = { state.selected?.let { send(TouchEditorIntent.ToggleHidden(it)) } },
            onReset = { send(TouchEditorIntent.Reset) },
            onDone = onDone,
            atBottom = panelOverlapsAtTop(panel, selectedRect, layout.safe),
            safe = layout.safe,
            onPlaced = { panel = it },
        )
    }
}

/** Picks the part under a finger (the picked one first, then the one drawn on top) and moves or pinches it. */
@Composable
private fun Modifier.editorGestures(
    layout: TouchLayout,
    selected: TouchPart?,
    panel: TouchRect?,
    send: (TouchEditorIntent) -> Unit,
): Modifier {
    val current by rememberUpdatedState(layout)
    val picked by rememberUpdatedState(selected)
    val panelRect by rememberUpdatedState(panel)
    return pointerInput(Unit) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val x = down.position.x.toDp().value
            val y = down.position.y.toDp().value
            if (panelRect?.contains(x, y) == true) return@awaitEachGesture
            val part = hitPart(current, picked, x, y)
            send(TouchEditorIntent.Select(part))
            if (part == null) return@awaitEachGesture
            down.consume()
            while (true) {
                val event = awaitPointerEvent()
                if (event.changes.none { it.pressed }) break
                val zoom = event.calculateZoom()
                val pan = event.calculatePan()
                if (zoom != 1f) send(TouchEditorIntent.Resize(part, zoom))
                if (pan != Offset.Zero) send(TouchEditorIntent.Move(part, pan.x.toDp().value, pan.y.toDp().value))
                event.changes.forEach { it.consume() }
            }
        }
    }
}

/**
 * Whether the panel, at the top of [safe], would cover [selected]: judged by its size and its
 * sides, which are the same wherever it sits, so it never flips back and forth.
 */
internal fun panelOverlapsAtTop(panel: TouchRect?, selected: TouchRect?, safe: TouchRect): Boolean =
    panel != null && selected != null &&
        selected.top < safe.top + panel.height && selected.left < panel.right && selected.right > panel.left

internal fun hitPart(layout: TouchLayout, selected: TouchPart?, x: Float, y: Float): TouchPart? {
    if (selected != null && layout.rect(selected).contains(x, y)) return selected
    return layout.rects.entries.lastOrNull { it.value.contains(x, y) }?.key
}

/** One part as the game draws it, with its handle. */
@Composable
private fun EditorPart(part: TouchPart, layout: TouchLayout, selected: Boolean, conflict: Boolean, hidden: Boolean, modifier: Modifier = Modifier) {
    val tokens = FsTheme.touchControls
    val colors = FsTheme.colors
    val handle = when {
        selected -> colors.accent
        conflict -> colors.warning
        else -> colors.textTertiary
    }
    val alpha = if (hidden) tokens.hiddenAlpha else tokens.editorControlAlpha
    Box(
        modifier
            .border(
                width = if (selected || conflict) FsTheme.focus.ringWidth else FsTheme.focus.borderWidth,
                color = handle,
                shape = FsTheme.shapes.small,
            ),
    ) {
        PartFace(part, layout, alpha)
    }
}

@Composable
private fun PartFace(part: TouchPart, layout: TouchLayout, opacity: Float) {
    val rect = layout.rect(part)
    val control = part.control
    when {
        part == TouchPart.LeftStick -> {
            val base = layout.stickBase(part)
            val zoneAlpha = FsTheme.touchControls.zoneAlpha * opacity
            Box(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = zoneAlpha }
                    .clip(FsTheme.shapes.small)
                    .background(FsTheme.colors.glass),
            )
            TouchStickFace(
                centerX = base / 2f,
                centerY = rect.height - base / 2f,
                knobX = base / 2f,
                knobY = rect.height - base / 2f,
                base = base,
                knob = layout.stickKnob(part),
                held = false,
                opacity = opacity,
                modifier = Modifier.fillMaxSize(),
            )
        }
        part == TouchPart.RightStick -> TouchStickFace(
            centerX = rect.width / 2f,
            centerY = rect.height / 2f,
            knobX = rect.width / 2f,
            knobY = rect.height / 2f,
            base = layout.stickBase(part),
            knob = layout.stickKnob(part),
            held = false,
            opacity = opacity,
            modifier = Modifier.fillMaxSize(),
        )
        part == TouchPart.DPad -> TouchDPadFace(pressed = emptySet(), opacity = opacity, modifier = Modifier.fillMaxSize())
        control != null -> TouchButton(
            label = stringResource(part.labelRes),
            pill = part.shape == TouchShape.Pill,
            focal = part == TouchPart.A,
            pressed = false,
            opacity = opacity,
            modifier = Modifier.fillMaxSize(),
        )
    }
}

/** The pause button's corner, which stays clear: a faint pause mark where the button sits. */
@Composable
private fun PauseCornerMark(corner: TouchRect) {
    val colors = FsTheme.colors
    val size = FsTheme.focus.minTarget
    Box(
        Modifier
            .absoluteOffset(x = (corner.centerX).dp - size / 2, y = (corner.centerY).dp - size / 2)
            .size(size)
            .clip(CircleShape)
            .border(FsTheme.focus.borderWidth, colors.textTertiary, CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painter = painterResource(R.drawable.ic_pause), contentDescription = null, tint = colors.textTertiary)
    }
}

/** What the game window keeps clear, as the touch controls do: bars, the cutout per the setting, and the gesture zones. */
@Composable
private fun editorEdges(): TouchEdges {
    val density = LocalDensity.current
    val safe = WindowInsets.fsSafeDrawing
    val insets = safe.union(WindowInsets.systemGestures)
    return with(density) {
        TouchEdges(
            left = insets.getLeft(this, LayoutDirection.Ltr).toDp().value,
            top = safe.getTop(this).toDp().value,
            right = insets.getRight(this, LayoutDirection.Ltr).toDp().value,
            bottom = insets.getBottom(this).toDp().value,
        )
    }
}

@Preview(name = "Light, Fold cover", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 905, heightDp = 369, showBackground = true)
@Preview(name = "Dark, Fold cover", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 905, heightDp = 369, showBackground = true)
@Preview(name = "Light, unfolded", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 884, heightDp = 804, showBackground = true)
@Preview(name = "Dark, unfolded", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 884, heightDp = 804, showBackground = true)
private annotation class EditorPreviews

@EditorPreviews
@Composable
private fun TouchLayoutEditorPreview() {
    FsTheme(animateStars = false) {
        TouchLayoutEditor(state = TouchEditorState(TouchLayouts(), selected = TouchPart.RT), onIntent = { _, _ -> }, onDone = {})
    }
}
