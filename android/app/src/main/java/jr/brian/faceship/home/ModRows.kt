package jr.brian.faceship.home

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import jr.brian.faceship.R
import jr.brian.faceship.ui.theme.FsPreviews
import jr.brian.faceship.ui.theme.FsTheme

/** A section title over the mod rows, with an optional hint line. */
@Composable
fun ModSectionHeader(
    title: String,
    modifier: Modifier = Modifier,
    hint: String? = null,
) {
    Column(
        modifier = modifier.padding(top = FsTheme.spacing.lg),
        verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.xs),
    ) {
        Text(
            text = title,
            style = FsTheme.typography.title,
            color = FsTheme.colors.textPrimary,
            modifier = Modifier.semantics { heading() },
        )
        if (hint != null) {
            Text(text = hint, style = FsTheme.typography.label, color = FsTheme.colors.textSecondary)
        }
    }
}

@FsPreviews
@Composable
private fun ModRowsPreview() {
    FsTheme {
        Column(
            modifier = Modifier
                .background(FsTheme.colors.background)
                .padding(FsTheme.spacing.xl),
            verticalArrangement = Arrangement.spacedBy(FsTheme.spacing.sm),
        ) {
            ModSectionHeader(
                title = stringResource(R.string.mods_on_title),
                hint = stringResource(R.string.mods_on_hint),
            )
        }
    }
}
