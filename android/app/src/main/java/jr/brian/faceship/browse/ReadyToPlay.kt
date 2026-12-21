package jr.brian.faceship.browse

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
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
import jr.brian.faceship.settings.ThemeChoice
import jr.brian.faceship.ui.components.EmptyState
import jr.brian.faceship.ui.components.FsButton
import jr.brian.faceship.ui.components.FsButtonStyle
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.components.StarBitBurst
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** Button width in [jr.brian.faceship.ui.theme.FsSpacing.xxxl] steps, so the buttons line up. */
private const val BUTTON_WIDTH_STEPS = 6

/** What a ready-to-play offer can answer, and its button's label. */
enum class ReadyAnswer(@param:StringRes val labelRes: Int) {
    TurnOnAndPlay(R.string.discover_turn_on_and_play),
    TurnOn(R.string.discover_turn_on),
    Play(R.string.home_play),
    SetUpGame(R.string.home_set_up_game),
    NotNow(R.string.discover_not_now),
}

/**
 * The offer's answers, the first being the primary one that takes focus. An update of a mod that
 * is on already ([on]) only needs Play or Not now. While [setupNeeded], Set up the game takes
 * Play's place, after Turn on for a mod that is off.
 */
fun readyAnswers(on: Boolean, setupNeeded: Boolean = false): List<ReadyAnswer> =
    when {
        on && setupNeeded -> listOf(ReadyAnswer.SetUpGame, ReadyAnswer.NotNow)
        on -> listOf(ReadyAnswer.Play, ReadyAnswer.NotNow)
        setupNeeded -> listOf(ReadyAnswer.TurnOn, ReadyAnswer.SetUpGame, ReadyAnswer.NotNow)
        else -> listOf(ReadyAnswer.TurnOnAndPlay, ReadyAnswer.TurnOn, ReadyAnswer.NotNow)
    }

/** The offer's message (it takes the mod's name), for a mod updated while [on] or not. */
@StringRes
fun readyMessageRes(on: Boolean): Int = if (on) R.string.discover_ready_updated_message else R.string.discover_ready_message

/**
 * What [this] answer asks of the mods list for the installed [folders]. Not now still reads the
 * list again, so an updated mod's new cover shows.
 */
fun ReadyAnswer.modsIntent(folders: List<String>): ModsIntent = when (this) {
    ReadyAnswer.TurnOnAndPlay, ReadyAnswer.Play -> ModsIntent.TurnOnNew(folders, play = true)
    ReadyAnswer.TurnOn -> ModsIntent.TurnOnNew(folders, play = false)
    ReadyAnswer.SetUpGame -> ModsIntent.OpenSetup
    ReadyAnswer.NotNow -> ModsIntent.Refresh
}

/** Sends [answer] for the offer in [details]: the mods list's part, then closes the offer. */
fun answerReady(
    answer: ReadyAnswer,
    details: ModDetailsUiState,
    onDetailsIntent: (ModDetailsIntent) -> Unit,
    onModsIntent: (ModsIntent) -> Unit,
) {
    onModsIntent(answer.modsIntent(details.readyFolders))
    onDetailsIntent(ModDetailsIntent.DismissReady)
}

/**
 * A finished install: [modName] is in the mods folder, off, or updated and still on ([on]), with
 * the theme's [StarBitBurst] behind the news; [setupNeeded] offers Set up the game in place of Play. The first of [readyAnswers] has focus; B is Not now (the caller's Back handler).
 */
@Composable
fun ReadyToPlayScreen(
    modName: String,
    onAnswer: (ReadyAnswer) -> Unit,
    modifier: Modifier = Modifier,
    on: Boolean = false,
    setupNeeded: Boolean = false,
) {
    val primary = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { primary.requestFocus() }
    }
    NebulaBackground(planet = true, modifier = modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing),
            contentAlignment = Alignment.Center,
        ) {
            StarBitBurst(modifier = Modifier.size(FsTheme.sky.starBitReach * 2))
            EmptyState(
                title = stringResource(R.string.discover_ready_title),
                message = stringResource(readyMessageRes(on), modName),
                showMark = false,
                modifier = Modifier.verticalScroll(rememberScrollState()),
                action = { ReadyButtons(answers = readyAnswers(on, setupNeeded), onAnswer = onAnswer, primaryFocus = primary) },
            )
        }
    }
}

@Composable
private fun ReadyButtons(
    answers: List<ReadyAnswer>,
    onAnswer: (ReadyAnswer) -> Unit,
    primaryFocus: FocusRequester,
    modifier: Modifier = Modifier,
) {
    val width = Modifier.widthIn(min = FsTheme.spacing.xxxl * BUTTON_WIDTH_STEPS)
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
    ) {
        answers.forEachIndexed { index, answer ->
            val primary = index == 0
            FsButton(
                text = stringResource(answer.labelRes),
                onClick = { onAnswer(answer) },
                style = if (primary) FsButtonStyle.Primary else FsButtonStyle.Secondary,
                modifier = if (primary) width.focusRequester(primaryFocus) else width,
            )
        }
    }
}

@FsPreviews
@Composable
private fun ReadyToPlayScreenPreview() {
    FsTheme {
        ReadyToPlayScreen(modName = stringResource(R.string.preview_mod_name), onAnswer = {})
    }
}

@FsPreviews
@Composable
private fun ReadyToPlayGalaxyPreview() {
    FsTheme(theme = ThemeChoice.Galaxy, reducedMotion = true) {
        ReadyToPlayScreen(modName = stringResource(R.string.preview_mod_name), onAnswer = {})
    }
}

@FsPreviews
@Composable
private fun ReadyToPlayUpdatedPreview() {
    FsTheme {
        ReadyToPlayScreen(modName = stringResource(R.string.preview_mod_name), onAnswer = {}, on = true)
    }
}
