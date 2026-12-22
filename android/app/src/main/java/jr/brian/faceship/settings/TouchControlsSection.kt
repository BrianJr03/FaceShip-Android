package jr.brian.faceship.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.touch.TouchControlsMode
import jr.brian.faceship.touch.TouchOpacity
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.components.FsSliderRow
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/**
 * Touch controls over the game: Auto, On or Off, one row each with "In use" on the current one,
 * and their opacity unless they are off. The game reads both as it starts.
 */
@Composable
internal fun TouchControlsSection(state: SettingsUiState, onIntent: (SettingsIntent) -> Unit) {
    SettingsSection(title = stringResource(R.string.settings_section_touch)) {
        Text(
            text = stringResource(R.string.settings_touch_note),
            style = FsTheme.typography.label,
            color = FsTheme.colors.textSecondary,
            modifier = Modifier.padding(horizontal = FsTheme.spacing.md, vertical = FsTheme.spacing.xs),
        )
        TouchModeRows(current = state.touchControls, onIntent = onIntent)
        if (state.touchControls != TouchControlsMode.Off) {
            FsSliderRow(
                title = stringResource(R.string.settings_touch_opacity_title),
                description = stringResource(R.string.settings_touch_opacity_description),
                valueLabel = stringResource(R.string.settings_touch_opacity_value, TouchOpacity.percent(state.touchOpacity)),
                fraction = TouchOpacity.fraction(state.touchOpacity),
                onStep = { onIntent(SettingsIntent.SetTouchOpacity(TouchOpacity.step(state.touchOpacity, it))) },
                onFraction = { onIntent(SettingsIntent.SetTouchOpacity(TouchOpacity.atFraction(it))) },
            )
        }
    }
}

@Composable
private fun ColumnScope.TouchModeRows(current: TouchControlsMode, onIntent: (SettingsIntent) -> Unit) {
    Text(
        text = stringResource(R.string.settings_touch_title),
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = Modifier.padding(start = FsTheme.spacing.md, top = FsTheme.spacing.xs),
    )
    TouchControlsMode.entries.forEach { mode ->
        val inUse = mode == current
        FsFocusRow(
            onClick = { onIntent(SettingsIntent.SetTouchControls(mode)) },
            selected = inUse,
            role = Role.RadioButton,
            modifier = Modifier.semantics { selected = inUse },
        ) {
            FsRowText(
                title = stringResource(mode.labelRes),
                description = stringResource(mode.descriptionRes),
                modifier = Modifier.weight(1f),
            )
            if (inUse) {
                Spacer(Modifier.width(FsTheme.spacing.lg))
                Text(
                    text = stringResource(R.string.settings_in_use),
                    style = FsTheme.typography.label,
                    color = FsTheme.colors.accent,
                )
            }
        }
    }
}

@FsPreviews
@Composable
private fun TouchControlsSectionPreview() {
    FsTheme {
        Column(Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            TouchControlsSection(state = SettingsUiState(), onIntent = {})
        }
    }
}

@FsPreviews
@Composable
private fun TouchControlsSectionOffPreview() {
    FsTheme {
        Column(Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            TouchControlsSection(state = SettingsUiState(touchControls = TouchControlsMode.Off), onIntent = {})
        }
    }
}
