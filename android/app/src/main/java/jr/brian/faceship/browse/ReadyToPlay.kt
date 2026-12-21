package jr.brian.faceship.browse

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Button width in [jr.brian.faceship.ui.theme.FsSpacing.xxxl] steps, so the three line up. */
private const val BUTTON_WIDTH_STEPS = 6

/** What a ready-to-play offer can answer. */
enum class ReadyAnswer { TurnOnAndPlay, TurnOn, NotNow }

/** What [this] answer asks of the mods list for the installed [folders]; null for Not now. */
fun ReadyAnswer.modsIntent(folders: List<String>): ModsIntent? = when (this) {
    ReadyAnswer.TurnOnAndPlay -> ModsIntent.TurnOnNew(folders, play = true)
    ReadyAnswer.TurnOn -> ModsIntent.TurnOnNew(folders, play = false)
    ReadyAnswer.NotNow -> null
}

/** Sends [answer] for the offer in [details]: the mods list's part, then closes the offer. */
fun answerReady(
    answer: ReadyAnswer,
    details: ModDetailsUiState,
    onDetailsIntent: (ModDetailsIntent) -> Unit,
    onModsIntent: (ModsIntent) -> Unit,
) {
    answer.modsIntent(details.readyFolders)?.let(onModsIntent)
    onDetailsIntent(ModDetailsIntent.DismissReady)
}

/**
 * A finished install: [modName] is in the mods folder, off. Turn on and play has focus; B is
 * Not now (the caller's Back handler).
 */
@Composable
fun ReadyToPlayScreen(modName: String, onAnswer: (ReadyAnswer) -> Unit, modifier: Modifier = Modifier) {
    val play = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { play.requestFocus() }
    }
    NebulaBackground(planet = true, modifier = modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing),
            contentAlignment = Alignment.Center,
        ) {
            EmptyState(
                title = stringResource(R.string.discover_ready_title),
                message = stringResource(R.string.discover_ready_message, modName),
                showMark = false,
                modifier = Modifier.verticalScroll(rememberScrollState()),
                action = { ReadyButtons(onAnswer = onAnswer, playFocus = play) },
            )
        }
    }
}

@Composable
private fun ReadyButtons(onAnswer: (ReadyAnswer) -> Unit, playFocus: FocusRequester, modifier: Modifier = Modifier) {
    val width = Modifier.widthIn(min = FsTheme.spacing.xxxl * BUTTON_WIDTH_STEPS)
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
    ) {
        FsButton(
            text = stringResource(R.string.discover_turn_on_and_play),
            onClick = { onAnswer(ReadyAnswer.TurnOnAndPlay) },
            modifier = width.focusRequester(playFocus),
        )
        FsButton(
            text = stringResource(R.string.discover_turn_on),
            onClick = { onAnswer(ReadyAnswer.TurnOn) },
            style = FsButtonStyle.Secondary,
            modifier = width,
        )
        FsButton(
            text = stringResource(R.string.discover_not_now),
            onClick = { onAnswer(ReadyAnswer.NotNow) },
            style = FsButtonStyle.Secondary,
            modifier = width,
        )
    }
}

@FsPreviews
@Composable
private fun ReadyToPlayScreenPreview() {
    FsTheme {
        ReadyToPlayScreen(modName = stringResource(R.string.preview_mod_name), onAnswer = {})
    }
}
