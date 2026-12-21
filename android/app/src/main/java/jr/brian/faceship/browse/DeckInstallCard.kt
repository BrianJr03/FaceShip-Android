package jr.brian.faceship.browse

import android.text.format.Formatter
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import jr.brian.faceship.R
import jr.brian.faceship.dual.TouchActionButton
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.failureReasonText
import jr.brian.faceship.ui.focus.focusControl
import jr.brian.faceship.ui.focus.fsFocusIndication
import jr.brian.faceship.ui.theme.FsTheme
import kotlinx.coroutines.isActive

/**
 * The offer after an install, else the running install, else Install for the mod in focus up top.
 * In the [rail] the offer shows only in the showcase beside it, so the card shows the mod as
 * installed and leaves focus there ([DeckCardFocus.Offer]). There, a card with no button takes
 * gamepad focus itself, so D-pad scrolls its text into view, and focus inside the card follows the
 * install ([ModDetailsUiState.deckCardFocus]). As the install moves on, the card scrolls fully into
 * view, buttons included ([deckCardInView]).
 */
@Composable
internal fun DeckInstallCard(
    state: ModDetailsUiState,
    onIntent: (ModDetailsIntent) -> Unit,
    onReady: (ReadyAnswer) -> Unit,
    modifier: Modifier = Modifier,
    rail: Boolean = false,
    setupNeeded: Boolean = false,
) {
    val focus = state.deckCardFocus
    val requesters = remember { DeckCardFocus.entries.associateWith { FocusRequester() } }
    val hold = remember { DeckCardFocusHold() }
    // Read while composing, before the old button leaves and takes focus with it.
    val follow = remember(focus) { rail && hold.follow(focus) }
    LaunchedEffect(focus) {
        if (!follow) return@LaunchedEffect
        withFrameNanos { }
        // The lost focus can land in the showcase after the first ask, so ask until it holds.
        try {
            repeat(CARD_FOCUS_FRAMES) {
                runCatching { requesters.getValue(focus).requestFocus() }
                withFrameNanos { }
                if (hold.inCard) return@LaunchedEffect
            }
        } finally {
            if (isActive) hold.settle()
        }
    }
    val cardFocus = if (rail && focus == DeckCardFocus.Card) {
        Modifier.focusRequester(requesters.getValue(DeckCardFocus.Card)).readOnlyFocus()
    } else {
        Modifier
    }
    FsCard(
        modifier = modifier
            .deckCardInView(state.deckCardPhase(rail))
            .onFocusChanged { hold.onFocusChanged(it.hasFocus) }
            .then(cardFocus),
    ) {
        when {
            state.deckShowsOffer(rail) -> DeckReady(
                modName = state.installTarget?.modName.orEmpty(),
                on = state.readyOn,
                setupNeeded = setupNeeded,
                onReady = onReady,
            )
            state.installing -> DeckInstalling(
                state = state,
                onIntent = onIntent,
                cancelFocus = requesters.getValue(DeckCardFocus.Cancel),
            )
            else -> DeckCardContent(
                card = state.deckCard,
                install = state.install,
                onIntent = onIntent,
                rail = rail,
                installFocus = requesters.getValue(DeckCardFocus.Install),
            )
        }
    }
}

private const val CARD_FOCUS_FRAMES = 10

/** A gamepad stop on text with nothing to press: shows the focus ring, A does nothing. */
private fun Modifier.readOnlyFocus(): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    fsFocusIndication(source, FsTheme.shapes.large, FsTheme.focus.scaleRow)
        .focusControl(onActivate = {}, interactionSource = source)
}

@Composable
private fun DeckReady(modName: String, on: Boolean, setupNeeded: Boolean, onReady: (ReadyAnswer) -> Unit) {
    val answers = readyAnswers(on, setupNeeded)
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(stringResource(R.string.discover_ready_title))
        CardText(stringResource(readyMessageRes(on), modName))
        TouchActionButton(
            text = stringResource(answers.first().labelRes),
            onClick = { onReady(answers.first()) },
            primary = true,
            compact = true,
            modifier = Modifier.fillMaxWidth(),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
            answers.drop(1).forEach { answer ->
                TouchActionButton(
                    text = stringResource(answer.labelRes),
                    onClick = { onReady(answer) },
                    compact = true,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
private fun DeckInstalling(state: ModDetailsUiState, onIntent: (ModDetailsIntent) -> Unit, cancelFocus: FocusRequester) {
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(stringResource(R.string.discover_deck_installing, state.installTarget?.modName.orEmpty()))
        InstallProgress(state.install)
        if (state.install is InstallStatus.Downloading) {
            TouchActionButton(
                text = stringResource(R.string.details_cancel),
                onClick = { onIntent(ModDetailsIntent.CancelInstall) },
                compact = true,
                modifier = Modifier.fillMaxWidth().focusRequester(cancelFocus),
            )
        }
    }
}

@Composable
private fun DeckCardContent(
    card: DeckCard,
    install: InstallStatus,
    onIntent: (ModDetailsIntent) -> Unit,
    rail: Boolean,
    installFocus: FocusRequester,
) {
    when (card) {
        DeckCard.None -> CardText(stringResource(R.string.discover_deck_pick))
        is DeckCard.Loading -> CardWithText(card.mod.name, stringResource(R.string.discover_deck_checking))
        is DeckCard.Problem -> CardWithText(
            title = card.mod.name,
            text = when (val problem = card.problem) {
                BrowseProblem.Offline -> stringResource(R.string.discover_deck_offline)
                is BrowseProblem.Error -> stringResource(R.string.discover_deck_problem, failureReasonText(problem.reason))
            },
        )
        is DeckCard.Blocked -> CardWithText(
            title = card.details.name,
            text = card.file?.let { blockerText(it) } ?: stringResource(R.string.details_no_files),
            warning = true,
        )
        is DeckCard.NotRiivolution -> NotRiivolutionNotice(card.details.name)
        is DeckCard.Ready -> if (rail) {
            RailReadyToInstall(card = card, install = install, onIntent = onIntent, installFocus = installFocus)
        } else {
            DeckReadyToInstall(card = card, install = install, onIntent = onIntent)
        }
    }
}

/** Name and file beside Install, one line each, so Install shows beside the filters on the deck. */
@Composable
private fun DeckReadyToInstall(card: DeckCard.Ready, install: InstallStatus, onIntent: (ModDetailsIntent) -> Unit) {
    val last = install.takeIf { it.fileId == card.file.id } ?: InstallStatus.Idle
    val installed = last is InstallStatus.Installed
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.md),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs)) {
                CardTitle(card.details.name, maxLines = 1)
                CardText(
                    stringResource(
                        R.string.discover_file_size,
                        card.file.name,
                        Formatter.formatShortFileSize(LocalContext.current, card.file.sizeBytes),
                    ),
                    maxLines = 1,
                )
            }
            TouchActionButton(
                text = stringResource(installLabel(installed, card.update)),
                onClick = { onIntent(ModDetailsIntent.InstallDeckCard) },
                enabled = !installed,
                primary = true,
                compact = true,
            )
        }
        InstallProgress(last)
    }
}

/**
 * The rail's narrow card: name and file in full, any progress or error, then Install last, so
 * focusing Install scrolls the whole card into view above it.
 */
@Composable
private fun RailReadyToInstall(
    card: DeckCard.Ready,
    install: InstallStatus,
    onIntent: (ModDetailsIntent) -> Unit,
    installFocus: FocusRequester,
) {
    val last = install.takeIf { it.fileId == card.file.id } ?: InstallStatus.Idle
    val installed = last is InstallStatus.Installed
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(card.details.name)
        CardText(
            stringResource(
                R.string.discover_file_size,
                card.file.name,
                Formatter.formatShortFileSize(LocalContext.current, card.file.sizeBytes),
            ),
        )
        InstallProgress(last)
        TouchActionButton(
            text = stringResource(installLabel(installed, card.update)),
            onClick = { onIntent(ModDetailsIntent.InstallDeckCard) },
            enabled = !installed,
            primary = true,
            compact = true,
            modifier = Modifier.fillMaxWidth().focusRequester(installFocus),
        )
    }
}

@Composable
private fun CardWithText(title: String, text: String, warning: Boolean = false) {
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        CardTitle(title)
        CardText(text = text, warning = warning)
    }
}

@Composable
private fun CardTitle(text: String, maxLines: Int = Int.MAX_VALUE) {
    Text(
        text = text,
        style = FsTheme.typography.title,
        color = FsTheme.colors.textPrimary,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun CardText(text: String, warning: Boolean = false, maxLines: Int = Int.MAX_VALUE) {
    Text(
        text = text,
        style = FsTheme.typography.body,
        color = if (warning) FsTheme.colors.warning else FsTheme.colors.textSecondary,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}
