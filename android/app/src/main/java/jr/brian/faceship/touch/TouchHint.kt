package jr.brian.faceship.touch

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The one-time hint over the game the first time the touch controls show: how to move, aim and
 * pause. A tap anywhere on it (or TalkBack's activate) dismisses it for good.
 */
@Composable
fun TouchHint(onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    val shape = FsTheme.shapes.large
    val dismissLabel = stringResource(R.string.touch_hint_dismiss)
    Row(
        modifier = modifier
            .widthIn(max = FsTheme.touchControls.hintMaxWidth)
            .clip(shape)
            .background(FsTheme.colors.glass)
            .border(FsTheme.focus.borderWidth, FsTheme.colors.glassBorder, shape)
            .pointerInput(Unit) { detectTapGestures { onDismiss() } }
            .semantics {
                onClick(label = dismissLabel) {
                    onDismiss()
                    true
                }
            }
            .padding(horizontal = FsTheme.spacing.lg, vertical = FsTheme.spacing.md),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = stringResource(R.string.touch_hint),
            style = FsTheme.typography.body,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.weight(1f, fill = false),
        )
        Spacer(Modifier.width(FsTheme.spacing.lg))
        Text(text = dismissLabel, style = FsTheme.typography.label, color = FsTheme.colors.accent)
    }
}

/** The game's window on a phone held sideways, a phone upright and an unfolded foldable, light and dark. */
@Preview(name = "Light, phone", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 800, heightDp = 360, showBackground = true)
@Preview(name = "Dark, phone", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 800, heightDp = 360, showBackground = true)
@Preview(name = "Light, phone upright", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 411, heightDp = 914, showBackground = true)
@Preview(name = "Dark, phone upright", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 411, heightDp = 914, showBackground = true)
@Preview(name = "Light, unfolded", uiMode = Configuration.UI_MODE_NIGHT_NO, widthDp = 841, heightDp = 701, showBackground = true)
@Preview(name = "Dark, unfolded", uiMode = Configuration.UI_MODE_NIGHT_YES, widthDp = 841, heightDp = 701, showBackground = true)
private annotation class TouchControlsPreviews

private object PreviewPad : TouchPad {
    override fun attach(): TouchPadAttach = TouchPadAttach.Attached(1)
    override fun detach() = Unit
    override fun setButton(button: TouchPadButton, down: Boolean) = true
    override fun setAxis(axis: TouchPadAxis, value: Float) = true
}

/** Gesture edges like a phone's back swipe and home bar. */
private val PreviewEdges = TouchEdges(left = 24f, right = 24f, bottom = 24f)

@Composable
private fun TouchControlsPreviewFrame(pressA: Boolean, hint: Boolean) {
    val input = remember { TouchControlsInput(PreviewPad).also { if (pressA) it.press(TouchControl.A, 0L); it.press(TouchControl.RT, 1L) } }
    val tokens = FsTheme.touchControls
    BoxWithConstraints(Modifier.fillMaxSize().background(FsTheme.colors.background)) {
        val layout = TouchFrame(maxWidth.value, maxHeight.value, PreviewEdges, tokens).layout()
        layout.shown.forEach { (part, rect) ->
            TouchPartControl(
                part = part,
                layout = layout,
                input = input,
                opacity = TouchOpacity.DEFAULT,
                modifier = Modifier
                    .absoluteOffset(x = rect.left.dp, y = rect.top.dp)
                    .size(rect.width.dp, rect.height.dp),
            )
        }
        if (hint) {
            Box(Modifier.align(Alignment.TopCenter).padding(FsTheme.spacing.lg)) {
                TouchHint(onDismiss = {})
            }
        }
    }
}

@TouchControlsPreviews
@Composable
private fun TouchControlsPreview() {
    FsTheme(animateStars = false) {
        TouchControlsPreviewFrame(pressA = false, hint = true)
    }
}

@TouchControlsPreviews
@Composable
private fun TouchControlsPressedPreview() {
    FsTheme(animateStars = false) {
        TouchControlsPreviewFrame(pressA = true, hint = false)
    }
}
