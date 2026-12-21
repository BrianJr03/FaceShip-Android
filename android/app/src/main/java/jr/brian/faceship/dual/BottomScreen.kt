package jr.brian.faceship.dual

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
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import jr.brian.faceship.R
import jr.brian.faceship.home.ModItem
import jr.brian.faceship.home.ModsIntent
import jr.brian.faceship.home.ModsUiState
import jr.brian.faceship.home.ModsViewModel
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

private const val ACTIONS_WEIGHT = 0.8f

/** The bottom screen wired to the home screen's [viewModel]. */
@Composable
fun BottomScreenRoute(viewModel: ModsViewModel, modifier: Modifier = Modifier) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    BottomScreen(state = state, onIntent = viewModel::onIntent, modifier = modifier)
}

/**
 * Touch only: the mod focused on the top screen (or a summary while Play or Import is), and big
 * Play and Import buttons.
 */
@Composable
fun BottomScreen(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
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
                val selected = state.selectedItem
                if (selected != null) ModDetails(selected) else HomeSummary(state)
            }
            BottomActions(
                state = state,
                onIntent = onIntent,
                modifier = Modifier.weight(ACTIONS_WEIGHT).fillMaxHeight(),
            )
        }
    }
}

@Composable
private fun BottomActions(
    state: ModsUiState,
    onIntent: (ModsIntent) -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.lg)) {
        TouchActionButton(
            text = stringResource(R.string.home_play),
            onClick = { onIntent(ModsIntent.Play) },
            enabled = state.canPlay,
            primary = true,
            modifier = Modifier.weight(1f).fillMaxWidth(),
        )
        TouchActionButton(
            text = stringResource(if (state.importing) R.string.mods_importing else R.string.mods_import),
            onClick = { onIntent(ModsIntent.PickZip) },
            enabled = !state.importing,
            modifier = Modifier.weight(1f).fillMaxWidth(),
        )
    }
}

/** Name, on or off with its load order, and the Riivolution XML files of [mod]. */
@Composable
fun ModDetails(mod: ModItem, modifier: Modifier = Modifier) {
    DetailsColumn(modifier = modifier) {
        DetailsTitle(mod.name)
        Text(
            text = mod.position?.let { stringResource(R.string.bottom_mod_on, it) }
                ?: stringResource(R.string.bottom_mod_off),
            style = FsTheme.typography.label,
            color = if (mod.enabled) FsTheme.colors.success else FsTheme.colors.textSecondary,
        )
        Text(
            text = stringResource(R.string.bottom_mod_xmls),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
            modifier = Modifier.padding(top = FsTheme.spacing.md).semantics { heading() },
        )
        if (mod.xmls.isEmpty()) {
            Text(
                text = stringResource(R.string.bottom_mod_no_xmls),
                style = FsTheme.typography.body,
                color = FsTheme.colors.textTertiary,
            )
        }
        mod.xmls.forEach { xml ->
            Text(text = xml, style = FsTheme.typography.body, color = FsTheme.colors.textPrimary)
        }
    }
}

/** How many mods are on (or that the game files are missing), and where the details come from. */
@Composable
fun HomeSummary(state: ModsUiState, modifier: Modifier = Modifier) {
    DetailsColumn(modifier = modifier) {
        DetailsTitle(stringResource(R.string.bottom_summary_title))
        if (!state.loading) {
            val on = state.mods.count { it.enabled }
            Text(
                text = if (state.gameFilesPresent) {
                    pluralStringResource(R.plurals.bottom_summary_on, on, on, state.mods.size)
                } else {
                    stringResource(R.string.bottom_summary_no_game)
                },
                style = FsTheme.typography.body,
                color = FsTheme.colors.textPrimary,
            )
        }
        Text(
            text = stringResource(R.string.bottom_summary_hint),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
            modifier = Modifier.padding(top = FsTheme.spacing.md),
        )
    }
}

@Composable
private fun DetailsColumn(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(FsTheme.spacing.sm),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
    ) {
        content()
    }
}

@Composable
private fun DetailsTitle(text: String) {
    Text(
        text = text,
        style = FsTheme.typography.title,
        color = FsTheme.colors.textPrimary,
        modifier = Modifier.semantics { heading() },
    )
}

@FsPreviews
@Composable
private fun BottomScreenModPreview() {
    FsTheme {
        val name = stringResource(R.string.preview_mod_name)
        BottomScreen(
            state = ModsUiState(
                loading = false,
                mods = listOf(
                    ModItem(
                        name = name,
                        enabled = true,
                        position = 1,
                        xmls = listOf(stringResource(R.string.preview_mod_xml)),
                    ),
                ),
                selectedMod = name,
            ),
            onIntent = {},
        )
    }
}

@FsPreviews
@Composable
private fun BottomScreenSummaryPreview() {
    FsTheme {
        BottomScreen(
            state = ModsUiState(
                loading = false,
                mods = listOf(
                    ModItem(stringResource(R.string.preview_mod_name), enabled = true, position = 1),
                    ModItem(stringResource(R.string.preview_mod_name_2), enabled = false),
                ),
                importing = true,
            ),
            onIntent = {},
        )
    }
}
