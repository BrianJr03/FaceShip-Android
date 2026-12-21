package jr.brian.faceship.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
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
import jr.brian.faceship.ui.components.FsCard
import jr.brian.faceship.ui.components.FsFocusRow
import jr.brian.faceship.ui.components.FsRowText
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** One row per ship size; "In use" marks [current]. A press resizes the top screen's ship at once. */
@Composable
internal fun ColumnScope.ShipSizeRows(current: ShipSize, onIntent: (SettingsIntent) -> Unit) {
    Text(
        text = stringResource(R.string.settings_ship_size_title),
        style = FsTheme.typography.label,
        color = FsTheme.colors.textSecondary,
        modifier = Modifier.padding(start = FsTheme.spacing.md, top = FsTheme.spacing.xs),
    )
    ShipSize.entries.forEach { size ->
        ShipSizeRow(
            size = size,
            inUse = size == current,
            onClick = { onIntent(SettingsIntent.SetShipSize(size)) },
        )
    }
    Spacer(Modifier.height(FsTheme.spacing.sm))
}

@Composable
private fun ShipSizeRow(size: ShipSize, inUse: Boolean, onClick: () -> Unit) {
    FsFocusRow(
        onClick = onClick,
        selected = inUse,
        role = Role.RadioButton,
        modifier = Modifier.semantics { selected = inUse },
    ) {
        FsRowText(title = stringResource(size.labelRes), modifier = Modifier.weight(1f))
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

@FsPreviews
@Composable
private fun ShipSizeRowsPreview() {
    FsTheme {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            ShipSizeRows(current = ShipSize.Large, onIntent = {})
        }
    }
}

@FsPreviews
@Composable
private fun ShipSizeRowsSmallPreview() {
    FsTheme {
        FsCard(modifier = Modifier.background(FsTheme.colors.background).padding(FsTheme.spacing.xl)) {
            ShipSizeRows(current = ShipSize.Small, onIntent = {})
        }
    }
}
