package jr.brian.faceship.cheats

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.NebulaBackground
import jr.brian.faceship.ui.focus.listEndMargin
import jr.brian.faceship.ui.system.fsSafeDrawing
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Cheats on the top screen: the title, then the [CheatsList] with gamepad focus on Import codes
 * once the installed game is known. With no game there is nothing to focus; L1/R1 and B still
 * leave the tab.
 */
@Composable
fun CheatsShowcase(
    state: CheatsUiState,
    onIntent: (CheatsIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    val importButton = remember { FocusRequester() }
    val ready = !state.loading && state.gameId != null
    LaunchedEffect(ready) {
        if (!ready) return@LaunchedEffect
        withFrameNanos { }
        runCatching { importButton.requestFocus() }
    }
    NebulaBackground(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.fsSafeDrawing),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        ) {
            Text(
                text = stringResource(R.string.cheats_title),
                style = FsTheme.typography.display,
                color = FsTheme.colors.textPrimary,
                modifier = Modifier
                    .padding(start = FsTheme.spacing.xl, top = FsTheme.spacing.xl, end = FsTheme.spacing.xl)
                    .semantics { heading() },
            )
            CheatsList(
                state = state,
                onIntent = onIntent,
                importButton = importButton,
                contentPadding = PaddingValues(
                    start = FsTheme.spacing.xl,
                    top = FsTheme.spacing.xl,
                    end = FsTheme.spacing.xl,
                    bottom = listEndMargin(),
                ),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@FsPreviews
@Composable
private fun CheatsShowcasePreview() {
    FsTheme {
        CheatsShowcase(
            state = CheatsUiState(loading = false, gameId = PREVIEW_GAME_ID, codes = previewCheats()),
            onIntent = {},
        )
    }
}
