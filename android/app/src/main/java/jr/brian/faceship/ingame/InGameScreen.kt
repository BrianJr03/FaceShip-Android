package jr.brian.faceship.ingame

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.dual.TouchActionButton
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val ACTIONS_WEIGHT = 0.8f

/**
 * Touch only, while the game runs: the mods applied this run and a big Quit to mods button,
 * which asks first. Nothing here takes focus; SDL owns the gamepad on the top screen.
 */
@Composable
fun InGameScreen(
    state: InGameUiState,
    onIntent: (InGameIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(modifier = modifier.fillMaxSize(), color = FsTheme.colors.background) {
        Row(
            modifier = Modifier
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .padding(FsTheme.spacing.xl),
            horizontalArrangement = Arrangement.spacedBy(FsTheme.spacing.xl),
        ) {
            FsCard(modifier = Modifier.weight(1f).fillMaxHeight()) {
                ActiveModsList(state.mods)
            }
            val actions = Modifier.weight(ACTIONS_WEIGHT).fillMaxHeight()
            if (state.confirmingQuit) {
                QuitConfirm(onIntent = onIntent, modifier = actions)
            } else {
                QuitButton(quitting = state.quitting, onIntent = onIntent, modifier = actions)
            }
        }
    }
}

/** The mods applied this run in load order, or why there are none. */
@Composable
fun ActiveModsList(mods: ActiveMods, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(FsTheme.spacing.sm),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
    ) {
        Text(
            text = stringResource(R.string.ingame_mods_title),
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        when (mods) {
            ActiveMods.Loading -> Unit
            ActiveMods.None -> ModsNote(stringResource(R.string.ingame_mods_none))
            ActiveMods.Unknown -> ModsNote(stringResource(R.string.ingame_mods_unknown))
            is ActiveMods.On -> mods.names.forEachIndexed { i, name ->
                Text(
                    text = stringResource(R.string.ingame_mod_entry, i + 1, name),
                    style = FsTheme.typography.body,
                    color = FsTheme.colors.textPrimary,
                )
            }
        }
    }
}

@Composable
private fun ModsNote(text: String) {
    Text(text = text, style = FsTheme.typography.body, color = FsTheme.colors.textSecondary)
}

@Composable
private fun QuitButton(quitting: Boolean, onIntent: (InGameIntent) -> Unit, modifier: Modifier = Modifier) {
    TouchActionButton(
        text = stringResource(if (quitting) R.string.ingame_quitting else R.string.ingame_quit),
        onClick = { onIntent(InGameIntent.RequestQuit) },
        enabled = !quitting,
        modifier = modifier.fillMaxWidth(),
    )
}

/** "Quit to mods? Unsaved progress is lost." with Quit and Keep playing. */
@Composable
fun QuitConfirm(onIntent: (InGameIntent) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.md)) {
        Text(
            text = stringResource(R.string.ingame_quit_confirm_title),
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            text = stringResource(R.string.ingame_quit_confirm_message),
            style = FsTheme.typography.body,
            color = FsTheme.colors.warning,
        )
        TouchActionButton(
            text = stringResource(R.string.ingame_quit_confirm_yes),
            onClick = { onIntent(InGameIntent.ConfirmQuit) },
            primary = true,
            modifier = Modifier.weight(1f).fillMaxWidth(),
        )
        TouchActionButton(
            text = stringResource(R.string.ingame_quit_confirm_no),
            onClick = { onIntent(InGameIntent.CancelQuit) },
            modifier = Modifier.weight(1f).fillMaxWidth(),
        )
    }
}

@FsPreviews
@Composable
private fun InGameScreenModsPreview() {
    FsTheme {
        InGameScreen(
            state = InGameUiState(
                mods = ActiveMods.On(
                    listOf(stringResource(R.string.preview_mod_name), stringResource(R.string.preview_mod_name_2)),
                ),
            ),
            onIntent = {},
        )
    }
}

@FsPreviews
@Composable
private fun InGameScreenConfirmPreview() {
    FsTheme {
        InGameScreen(state = InGameUiState(mods = ActiveMods.None, confirmingQuit = true), onIntent = {})
    }
}
