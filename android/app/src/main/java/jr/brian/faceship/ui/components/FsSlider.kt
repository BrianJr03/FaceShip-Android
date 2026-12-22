package jr.brian.faceship.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.coerceAtLeast
import jr.brian.faceship.R
import jr.brian.faceship.ui.focus.animateFocusFill
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * A slider row inside an [FsCard]: the title and its value, over a track. With gamepad focus,
 * left and right step it ([onStep] with -1 or 1); at an end the press moves focus on as usual. A
 * tap or a drag on the track picks a point ([onFraction], 0 to 1), saved when the finger lifts.
 * [fraction] is where the value sits on the track and [valueLabel] says it in words.
 */
@Composable
fun FsSliderRow(
    title: String,
    valueLabel: String,
    fraction: Float,
    onStep: (Int) -> Unit,
    onFraction: (Float) -> Unit,
    modifier: Modifier = Modifier,
    description: String? = null,
) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    val colors = FsTheme.colors
    val shape = FsTheme.shapes.medium
    val fill by animateFocusFill(focused = focused, rest = Color.Transparent, focusedColor = colors.glassHigh)
    val step by rememberUpdatedState(onStep)
    val current by rememberUpdatedState(fraction)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = FsTheme.focus.minTarget)
            .fsFocusIndication(source, shape, FsTheme.focus.scaleRow)
            .clip(shape)
            .background(fill)
            .onKeyEvent { event ->
                val direction = when (event.key) {
                    Key.DirectionLeft -> -1
                    Key.DirectionRight -> 1
                    else -> return@onKeyEvent false
                }
                val atEnd = (direction < 0 && current <= 0f) || (direction > 0 && current >= 1f)
                if (atEnd) return@onKeyEvent false
                if (event.type == KeyEventType.KeyDown) step(direction)
                true
            }
            .focusControl(onActivate = {}, interactionSource = source)
            .semantics {
                stateDescription = valueLabel
                progressBarRangeInfo = ProgressBarRangeInfo(fraction, 0f..1f)
                setProgress { target ->
                    onFraction(target.coerceIn(0f, 1f))
                    true
                }
            }
            .padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.md),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            FsRowText(title = title, description = description, modifier = Modifier.weight(1f))
            Spacer(Modifier.width(FsTheme.spacing.lg))
            Text(text = valueLabel, style = FsTheme.typography.title, color = colors.textPrimary)
        }
        FsSliderTrack(fraction = fraction, onFraction = onFraction)
    }
}

/** The track: accent up to [fraction], a thumb there. Touch drags show at once and save on lift. */
@Composable
private fun FsSliderTrack(fraction: Float, onFraction: (Float) -> Unit, modifier: Modifier = Modifier) {
    val tokens = FsTheme.focus
    val colors = FsTheme.colors
    var dragged by remember { mutableStateOf<Float?>(null) }
    val save by rememberUpdatedState(onFraction)
    val shown = (dragged ?: fraction).coerceIn(0f, 1f)
    BoxWithConstraints(
        modifier = modifier
            .fillMaxWidth()
            .height(FsTheme.focus.minTarget)
            .pointerInput(Unit) {
                detectTapGestures { save((it.x / size.width).coerceIn(0f, 1f)) }
            }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragStart = { dragged = (it.x / size.width).coerceIn(0f, 1f) },
                    onDragEnd = {
                        dragged?.let(save)
                        dragged = null
                    },
                    onDragCancel = { dragged = null },
                ) { change, _ ->
                    dragged = (change.position.x / size.width).coerceIn(0f, 1f)
                }
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        val travel = (maxWidth - tokens.sliderThumb).coerceAtLeast(tokens.sliderTrack)
        Box(
            Modifier
                .fillMaxWidth()
                .height(tokens.sliderTrack)
                .clip(FsTheme.shapes.pill)
                .background(colors.glassHigh),
        )
        Box(
            Modifier
                .width(travel * shown + tokens.sliderThumb / 2)
                .height(tokens.sliderTrack)
                .clip(FsTheme.shapes.pill)
                .background(colors.accentFill),
        )
        Box(
            Modifier
                .offset(x = travel * shown)
                .size(tokens.sliderThumb)
                .clip(CircleShape)
                .background(colors.accentFillHigh)
                .border(FsTheme.focus.borderWidth, colors.accent, CircleShape),
        )
    }
}

@FsPreviews
@Composable
private fun FsSliderRowPreview() {
    FsTheme {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            FsSliderRow(
                title = stringResource(R.string.preview_row_title),
                description = stringResource(R.string.preview_row_description),
                valueLabel = stringResource(R.string.preview_slider_value),
                fraction = 0.3f,
                onStep = {},
                onFraction = {},
            )
        }
    }
}
