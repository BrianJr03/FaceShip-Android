package jr.brian.faceship.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.components.FsSwitchRow
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * The settings, a titled card per section. Rows take gamepad focus on the top screen and taps on
 * the deck; [firstRow] is where the top screen puts focus first.
 */
@Composable
fun SettingsList(
    state: SettingsUiState,
    onIntent: (SettingsIntent) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(),
    firstRow: FocusRequester? = null,
) {
    Column(
        modifier = modifier
            .verticalScroll(rememberScrollState())
            .padding(contentPadding),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xl),
    ) {
        SettingsSection(title = stringResource(R.string.settings_section_appearance)) {
            FsSwitchRow(
                title = stringResource(R.string.settings_animate_stars_title),
                description = stringResource(
                    if (FsTheme.motion.reduced) R.string.settings_animate_stars_reduced else R.string.settings_animate_stars_description,
                ),
                checked = state.animateStars,
                onCheckedChange = { onIntent(SettingsIntent.SetAnimateStars(it)) },
                modifier = if (firstRow != null) Modifier.focusRequester(firstRow) else Modifier,
            )
            FsFocusRow(onClick = { onIntent(SettingsIntent.ResetShipPosition) }) {
                FsRowText(
                    title = stringResource(R.string.settings_reset_ship_title),
                    description = stringResource(R.string.settings_reset_ship_description),
                )
            }
        }
    }
}

@Composable
private fun SettingsSection(title: String, rows: @Composable ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm)) {
        Text(
            text = title,
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier
                .padding(start = FsTheme.spacing.xs)
                .semantics { heading() },
        )
        FsCard(content = rows)
    }
}

@FsPreviews
@Composable
private fun SettingsListPreview() {
    FsTheme {
        SettingsList(
            state = SettingsUiState(animateStars = true),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}

@FsPreviews
@Composable
private fun SettingsListOffPreview() {
    FsTheme(reducedMotion = true) {
        SettingsList(
            state = SettingsUiState(animateStars = false),
            onIntent = {},
            modifier = Modifier.background(FsTheme.colors.background),
            contentPadding = PaddingValues(FsTheme.spacing.xl),
        )
    }
}
