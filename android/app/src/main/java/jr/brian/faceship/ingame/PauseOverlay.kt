package jr.brian.faceship.ingame

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsIconButton
import jr.brian.faceship.ui.focus.LocalDeckGamepad
import jr.brian.faceship.ui.focus.isBackKey
import jr.brian.faceship.ui.system.fsSafeDrawing
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * One screen: the run deck over the whole game while it is paused, gamepad first. Focus starts
 * on its first control; B backs out of a question, else goes back to the game, as does Back to
 * game.
 */
@Composable
fun PauseOverlay(
    state: InGameUiState,
    onIntent: (InGameIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { focus.requestFocus(FocusDirection.Enter) }
    }
    CompositionLocalProvider(LocalDeckGamepad provides true) {
        InGameScreen(
            state = state,
            onIntent = onIntent,
            onResume = { onIntent(InGameIntent.Resume) },
            modifier = modifier
                .onKeyEvent { event ->
                    if (!event.isBackKey()) return@onKeyEvent false
                    if (event.type == KeyEventType.KeyDown && event.nativeKeyEvent.repeatCount == 0) {
                        onIntent(InGameIntent.Back)
                    }
                    true
                }
                .focusRequester(focus)
                .focusGroup(),
        )
    }
}

/**
 * One screen: a small touch button that opens the [PauseOverlay], for the game's top end corner
 * (its view is only as big as the button, so every other touch reaches the game). It never takes
 * focus, so the gamepad stays with the game.
 */
@Composable
fun PauseButton(onPause: () -> Unit, modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .windowInsetsPadding(WindowInsets.fsSafeDrawing)
            .padding(FsTheme.spacing.sm),
    ) {
        FsIconButton(
            icon = painterResource(R.drawable.ic_pause),
            contentDescription = stringResource(R.string.ingame_pause_open),
            onClick = onPause,
        )
    }
}

/**
 * "Back pauses", in the corner the pause button would take, while [visible]: once, at the start
 * of a run with the button hidden. Text only, so it never takes focus or a touch from the game.
 */
@Composable
fun BackPausesHint(visible: Boolean, modifier: Modifier = Modifier) {
    val alpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = FsTheme.motion.fade(),
        label = "backPausesHint",
    )
    if (alpha == 0f) return
    Box(
        modifier = modifier
            .graphicsLayer { this.alpha = alpha }
            .windowInsetsPadding(WindowInsets.fsSafeDrawing)
            .padding(FsTheme.spacing.sm),
    ) {
        Text(
            text = stringResource(R.string.ingame_back_pauses),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier
                .background(FsTheme.colors.glassHigh, FsTheme.shapes.pill)
                .border(FsTheme.focus.borderWidth, FsTheme.colors.glassBorder, FsTheme.shapes.pill)
                .padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.sm)
                .semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
}

@FsPreviews
@Composable
private fun PauseOverlayPreview() {
    FsTheme(animateStars = false) {
        PauseOverlay(
            state = InGameUiState(
                mods = ActiveMods.On(listOf(stringResource(R.string.preview_mod_name))),
                playedMillis = 754_000L,
                paused = true,
            ),
            onIntent = {},
        )
    }
}

@FsPreviews
@Composable
private fun PauseButtonPreview() {
    FsTheme {
        PauseButton(onPause = {})
    }
}

@FsPreviews
@Composable
private fun BackPausesHintPreview() {
    FsTheme {
        BackPausesHint(visible = true)
    }
}
