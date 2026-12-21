package jr.brian.faceship.deck

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Game files missing, on the deck: the folder to copy them to, large enough to read from a desk, and
 * how. [oneScreen] when the checklist is on the same screen, so the note doesn't send the player to
 * the top screen.
 */
@Composable
fun DeckSetupNote(path: String, modifier: Modifier = Modifier, oneScreen: Boolean = false) {
    Column(
        modifier = modifier.fillMaxWidth().padding(FsTheme.spacing.sm),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
    ) {
        Text(
            text = stringResource(R.string.bottom_setup_copy_to),
            style = FsTheme.typography.label,
            color = FsTheme.colors.warning,
        )
        Text(text = path, style = FsTheme.typography.title, color = FsTheme.colors.textPrimary)
        Text(
            text = stringResource(if (oneScreen) R.string.setup_how_to_one_screen else R.string.bottom_setup_how_to),
            style = FsTheme.typography.body,
            color = FsTheme.colors.textSecondary,
        )
    }
}

@FsPreviews
@Composable
private fun DeckSetupNotePreview() {
    FsTheme {
        FsCard {
            DeckSetupNote(path = stringResource(R.string.preview_setup_path))
        }
    }
}

@FsPreviews
@Composable
private fun DeckSetupNoteOneScreenPreview() {
    FsTheme {
        FsCard {
            DeckSetupNote(path = stringResource(R.string.preview_setup_path), oneScreen = true)
        }
    }
}
